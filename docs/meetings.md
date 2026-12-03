# Meetings

## Take notes now

Press **Start notes** in the sidebar, or next to a meeting under **Coming up**. There is no bot to invite and nothing to schedule. Vyrra transcribes your microphone and your computer’s audio, so it works with Zoom, Google Meet, Teams, Slack or a call in any browser. Tell the people in the meeting that you are taking notes.

The first time on macOS, the system asks for Microphone and Screen & System Audio Recording access. Vyrra uses only the audio. If one is declined, notes continue with the other, and the note says which one is missing.

Without Screen & System Audio Recording, notes hold only your side of the call. **Meetings** says so in one line before you start and offers **Turn on system audio**. A note that is missing the call says **Mic only** under its title, with the same link. It has macOS ask again, then you turn Vyrra Desktop on in System Settings and choose **Quit & Reopen**. macOS keeps this permission against the signature of the copy of an app that first asked for it. If the switch already looks on and Vyrra still hears only your microphone, the entry belongs to an earlier copy that was signed differently. The same button clears that entry first. To do it by hand, select Vyrra Desktop in the first list, **Screen & System Audio Recording**, remove it with **−**, add it again with **+** and turn it on. Then quit and reopen Vyrra. On macOS 13 the setting is called **Screen Recording**.

While notes run, the transcript is live. The sentence being spoken appears in lighter text about a second behind the voice and is corrected as more of it is heard. At the next pause it is saved and turns into normal text. **Me** is your microphone and **Them** is everything else. When your microphone picks up your speakers, the call is written once, under **Them**. On a Mac with Apple silicon the speech model runs on the graphics chip, which keeps the text close behind the voice. The larger the speech model, the fewer wrong words. Vyrra skips stretches with no speech and leaves out what the speech model is known to invent over silence and noise: video sign-offs such as “See you next time” or “Thanks for watching”, a line that says only “Thank you” or “Bye”, and the extra copies of a sentence repeated three or more times in a row. On the rare occasion someone really says one of those, it is left out too. Type your own notes in **My notes**, which saves as you type. **Pause** and **Stop** stay at the top of the note however far it scrolls, and a floating pill has the same two buttons over any other app. The sidebar shows the timer and opens the note. Capture stops on its own after 20 minutes of silence.

Press **Stop** and Vyrra finishes the transcript. Quitting Vyrra ends a note the same way and keeps its transcript. Press **Write AI notes** on the note for a summary, key points, decisions and action items. To get them after every note without asking, turn on **Write AI notes automatically** in **Settings → Meetings**. They come from the optional on-device writing model, a one-time download, and include your own notes. A note that holds less than about two sentences has too little to write them from. Use **Ask** for questions such as “What did we decide about pricing?” Answers come only from that meeting and stay on the device. Rename, copy, export or delete a note from its page. **Meetings** lists every note with search.

On macOS, connect Apple Calendar to list the next two days of meetings under **Coming up** with **Join** and **Start notes**. Calendar data is read on this Mac and is not uploaded.

## Schedule notes ahead

Open **Meetings** and choose the calendar-plus button. On macOS you can pick from Apple Calendar. On either platform you can import an `.ics` file. For an invitation with attendees, enter your calendar email to show accepted invitations. Select the occurrence, choose how to join and confirm. A file import is a snapshot. Cancel and reselect the occurrence if the organizer changes it. Apple Calendar plans follow updates while Vyrra is running.

## On this computer

Install the speech model in **Dictate**. In **Settings → Meetings**, select the calling app on macOS. On Windows the input is system output. Vyrra opens the selected call and shows a floating stop button at the scheduled time. It uses the microphone and the chosen application’s audio on macOS, including other tabs in that app, or all output on Windows. Tell participants before the scheduled capture. Normal provider sign-in and host admission still apply. Keep Vyrra and the computer awake. Use the stop button when you leave early. Saved transcript text stays on the device. The optional local writing model can produce a summary, decisions and proposed action items from the transcript. Review the output before sharing.

## Self-hosted participant

Run an Attendee server with its API, scheduler, database, worker and the meeting provider configuration you intend to use. Follow the upstream deployment and authentication instructions. [Attendee self-hosting](https://github.com/attendee-labs/attendee)

In **Settings → Meetings**, enter your server origin and import a text file containing its API key. The app puts the key in Keychain on macOS or Credential Manager on Windows. An HTTPS endpoint allows you to use a separate server. Loopback HTTP works for local development.

Set a display name. Hover over or focus the avatar to choose a PNG or JPEG. The reset icon restores Vyrra’s mark. The identity is captured when you schedule a participant. During scheduling Vyrra sends the name, cropped image, join time and selected meeting link to your server. Once scheduled, the server can join while the desktop is closed. It sends a note-taking disclosure to meeting chat, requests meeting captions and disables saved media. The provider controls guest entry, captions and how the bot image appears. Some organizations disable guests, chat or captions. An unavailable caption stream can produce an empty transcript. [Scheduled participants](https://github.com/attendee-labs/attendee/blob/main/docs/scheduled_bots.md)

Use the refresh icon on the meeting to retrieve current status and notes. Stop or cancel acts on the server. Deleting a finished meeting in Vyrra removes its local copy. The server operator controls retention of the server copy.
