import CoreGraphics
import CoreMedia
import Foundation
import ScreenCaptureKit

// Capture meeting audio. "system" captures every application's output except Vyrra's own;
// any other value is the bundle identifier of one calling application. No screen output is registered.
private final class MeetingAudio: NSObject, SCStreamOutput, SCStreamDelegate {
    let lock = NSLock()
    var stream: SCStream?
    var failed = false
    var refused = false
    // The user ended the capture from the macOS menu bar. It is not started again behind their back.
    var ended = false
    var pcm: [Float] = []
    var phase = 0.0
    var sum = 0.0
    var count = 0

    func start(_ bundle: String, _ again: Bool) async throws {
        let content: SCShareableContent
        do { content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: false) } catch {
            // macOS withholds this list from an app it refuses. Count any failure here as a refusal
            // while macOS reports no access, in case a release reports it with another error. Not
            // when notes are opening their capture again: what fails then is more likely the
            // capture service on its way back, and only ScreenCaptureKit's own word is a refusal.
            refused = declined(error) || (!again && !CGPreflightScreenCaptureAccess())
            throw error
        }
        guard let display = content.displays.first else { throw CocoaError(.fileNoSuchFile) }
        let filter: SCContentFilter
        if bundle == "system" {
            filter = SCContentFilter(display: display, excludingApplications: [], exceptingWindows: [])
        } else {
            guard let app = content.applications.first(where: { $0.bundleIdentifier == bundle }) else { throw CocoaError(.fileNoSuchFile) }
            filter = SCContentFilter(display: display, including: [app], exceptingWindows: [])
        }
        let config = SCStreamConfiguration()
        config.width = 2; config.height = 2; config.minimumFrameInterval = CMTime(value: 1, timescale: 1)
        config.capturesAudio = true; config.excludesCurrentProcessAudio = true; config.sampleRate = 48_000; config.channelCount = 1
        let capture = SCStream(filter: filter, configuration: config, delegate: self)
        try capture.addStreamOutput(self, type: .audio, sampleHandlerQueue: DispatchQueue(label: "com.vyrra.meeting.audio"))
        do { try await capture.startCapture() } catch { refused = declined(error); throw error }
        stream = capture
    }
    private func declined(_ error: Error) -> Bool { (error as? SCStreamError)?.code == .userDeclined }
    // macOS ends a capture when its capture service restarts, which it can do in the middle of a call.
    func stream(_ stream: SCStream, didStopWithError error: Error) {
        let reason = error as NSError
        lock.lock(); defer { lock.unlock() }
        failed = true
        ended = reason.domain == SCStreamErrorDomain && reason.code == SCStreamError.Code.userStopped.rawValue
    }
    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .audio, sample.isValid, let description = sample.formatDescription,
              let format = CMAudioFormatDescriptionGetStreamBasicDescription(description)?.pointee else { return }
        lock.lock(); defer { lock.unlock() }
        guard !failed else { return }
        guard format.mFormatID == kAudioFormatLinearPCM, format.mFormatFlags & kAudioFormatFlagIsFloat != 0,
              format.mBitsPerChannel == 32, format.mChannelsPerFrame == 1, format.mSampleRate >= 16000,
              let block = sample.dataBuffer else { failed = true; return }
        // The reader is two minutes behind. What it has no room for is left out; the capture is not broken.
        guard pcm.count <= 16_000 * 120 else { return }
        let n = sample.numSamples
        var frames = [Float](repeating: 0, count: n)
        let result = frames.withUnsafeMutableBytes { bytes in
            guard let address = bytes.baseAddress else { return noErr }
            return CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: bytes.count, destination: address)
        }
        guard result == noErr else { failed = true; return }
        for value in frames {
            sum += Double(value); count += 1; phase += 16_000
            if phase >= format.mSampleRate { pcm.append(Float(sum / Double(count))); sum = 0; count = 0; phase -= format.mSampleRate }
        }
    }
}
// Sets `refused` when macOS, rather than a missing display or application, turned the capture down.
// A refusal can arrive with no prompt and with the switch in System Settings still on, because macOS
// keeps the permission against the signature of the copy that first asked for it. Once macOS has
// listed what can be captured, a later failure counts only if ScreenCaptureKit calls it a refusal.
// `again` is set when notes that already asked for the capture are opening it once more.
@_cdecl("vyrra_meeting_audio_open")
public func openAudio(_ bundle: UnsafePointer<CChar>, _ again: Bool, _ refused: UnsafeMutablePointer<Bool>) -> UnsafeMutableRawPointer? {
    let id = String(cString: bundle), result = DispatchSemaphore(value: 0), audio = MeetingAudio()
    Task {
        do { try await audio.start(id, again) } catch { audio.failed = true }
        result.signal()
    }
    // The permission dialog belongs to the app. Keep this wait off the UI thread.
    result.wait()
    // The stream's delegate can mark a failure from its own queue. Read the outcome once.
    audio.lock.lock(); let failed = audio.failed, declined = audio.refused; audio.lock.unlock()
    refused.pointee = failed && declined
    return failed ? nil : Unmanaged.passRetained(audio).toOpaque()
}
@_cdecl("vyrra_meeting_audio_read")
public func readAudio(_ handle: UnsafeMutableRawPointer, _ dest: UnsafeMutablePointer<Float>, _ capacity: Int32) -> Int32 {
    let source = Unmanaged<MeetingAudio>.fromOpaque(handle).takeUnretainedValue()
    source.lock.lock(); defer { source.lock.unlock() }
    // -1: the capture stopped and can be opened again. -2: the user ended it.
    guard !source.failed else { return source.ended ? -2 : -1 }
    let n = min(source.pcm.count, Int(capacity)); if n > 0 { source.pcm.withUnsafeBufferPointer { dest.update(from: $0.baseAddress!, count: n) }; source.pcm.removeFirst(n) }
    return Int32(n)
}
@_cdecl("vyrra_meeting_audio_close")
public func closeAudio(_ handle: UnsafeMutableRawPointer) {
    let source = Unmanaged<MeetingAudio>.fromOpaque(handle).takeRetainedValue()
    let done = DispatchSemaphore(value: 0)
    Task { try? await source.stream?.stopCapture(); source.stream = nil; done.signal() }
    done.wait()
}

import EventKit
private struct CalendarCall: Encodable {
    let uid: String, title: String, url: String
    let startMs: Int64, endMs: Int64
}
private func calendarStore(_ prompt: Bool) -> EKEventStore? {
    let store = EKEventStore(), status = EKEventStore.authorizationStatus(for: .event)
    if status == .notDetermined && prompt {
        let done = DispatchSemaphore(value: 0)
        if #available(macOS 14, *) { store.requestFullAccessToEvents { _, _ in done.signal() } }
        else { store.requestAccess(to: .event) { _, _ in done.signal() } }
        done.wait()
    }
    if #available(macOS 14, *) { guard EKEventStore.authorizationStatus(for: .event) == .fullAccess else { return nil } }
    else { guard EKEventStore.authorizationStatus(for: .event) == .authorized else { return nil } }
    return store
}
private func callLink(_ event: EKEvent, _ links: NSDataDetector) -> URL? {
    let text = [event.url?.absoluteString, event.location, event.notes].compactMap { $0 }.joined(separator: "\n")
    for result in links.matches(in: text, range: NSRange(text.startIndex..., in: text)) {
        guard let url = result.url, let host = url.host?.lowercased(), url.scheme == "https",
              host == "meet.google.com" || host == "teams.microsoft.com" || host == "teams.cloud.microsoft" || host == "teams.live.com" || host == "zoom.us" || host.hasSuffix(".zoom.us") || host == "zoomgov.com" || host.hasSuffix(".zoomgov.com") else { continue }
        return url
    }
    return nil
}
private func occurrenceKey(_ event: EKEvent) -> String {
    let occurrence = event.hasRecurrenceRules || event.isDetached ? String(Int64((event.occurrenceDate ?? event.startDate).timeIntervalSince1970)) : "single"
    return "apple:" + event.calendarItemIdentifier + "/" + occurrence
}
private func row(_ event: EKEvent, _ url: URL?) -> CalendarCall {
    CalendarCall(uid: occurrenceKey(event), title: event.title ?? "Meeting", url: url?.absoluteString ?? "", startMs: Int64(event.startDate.timeIntervalSince1970*1000), endMs: Int64(event.endDate.timeIntervalSince1970*1000))
}
private func encoded(_ rows: [CalendarCall]) -> UnsafeMutablePointer<CChar>? {
    guard let data = try? JSONEncoder().encode(rows), let json = String(data: data, encoding: .utf8) else { return nil }; return strdup(json)
}
// Accepted calls with a supported conference link, for scheduling and reconciliation.
@_cdecl("vyrra_calendar_calls")
public func calendarCalls(_ prompt: Bool) -> UnsafeMutablePointer<CChar>? {
    guard let store = calendarStore(prompt), let links = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.link.rawValue) else { return nil }
    let now = Date(), range = store.predicateForEvents(withStart: now.addingTimeInterval(-86400), end: now.addingTimeInterval(90*86400), calendars: nil)
    var rows = [CalendarCall]()
    for event in store.events(matching: range) where !event.isAllDay && event.status != .canceled && event.endDate > now {
        let guests = event.attendees ?? []
        guard guests.isEmpty || event.organizer?.isCurrentUser == true || guests.contains(where: { $0.isCurrentUser && $0.participantStatus == .accepted }) else { continue }
        if let url = callLink(event, links) { rows.append(row(event, url)) }
    }
    return encoded(rows)
}
// Timed events in progress or starting within two days that the user has not declined. The link is optional.
@_cdecl("vyrra_calendar_events")
public func calendarEvents(_ prompt: Bool) -> UnsafeMutablePointer<CChar>? {
    guard let store = calendarStore(prompt), let links = try? NSDataDetector(types: NSTextCheckingResult.CheckingType.link.rawValue) else { return nil }
    let now = Date(), range = store.predicateForEvents(withStart: now.addingTimeInterval(-12*3600), end: now.addingTimeInterval(2*86400), calendars: nil)
    var rows = [CalendarCall]()
    for event in store.events(matching: range).sorted(by: { $0.startDate < $1.startDate }) where !event.isAllDay && event.status != .canceled && event.endDate > now {
        if (event.attendees ?? []).contains(where: { $0.isCurrentUser && $0.participantStatus == .declined }) { continue }
        rows.append(row(event, callLink(event, links)))
        if rows.count >= 40 { break }
    }
    return encoded(rows)
}
@_cdecl("vyrra_calendar_free")
public func freeCalendar(_ value: UnsafeMutablePointer<CChar>) { free(value) }
