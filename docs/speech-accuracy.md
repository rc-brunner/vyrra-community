# Measuring local dictation

Final dictation and imported WAV files use five-candidate beam search in the local Whisper engine. Live meeting slices keep greedy decoding so words and capture controls remain responsive. Language selection, vocabulary prompts, translation, silence rejection and local model verification are unchanged. No audio, results or vocabulary are sent to a service.

A matched test used the entire 73-clip validation split of the [LibriSpeech ASR test subset](https://huggingface.co/datasets/hf-internal-testing/librispeech_asr_dummy) on Apple silicon. Each file was converted to mono 16 kHz PCM. With multilingual Base and automatic language detection, the earlier decoder made 118 edits across 1,150 reference words (10.26% word error rate). The new final decoder made 114 (9.91%). Total decode time went from 5.79 s to 7.74 s, excluding model loading. With multilingual Small on those same clips, greedy made 82 edits and beam made 77 (6.70% WER), in 14.47 s and 18.15 s respectively. Models are user-selected. No extra download is required for Base. This is clean, read English from one speaker. It does not measure other languages, noisy microphones, punctuation, or overlapping callers.

To repeat the test, set VYRRA_TEST_MODEL to the pinned Base model and VYRRA_TEST_CORPUS to a local TSV with absolute WAV path and reference text. Set VYRRA_TEST_MODEL_ID when comparing another catalog model. In apps/desktop/src-tauri run `cargo test --locked --lib paired_local_speech_accuracy -- --ignored --nocapture`. The harness alternates the order and prints only aggregate figures. Word errors count insertions, deletions and substitutions after normalizing case and punctuation.

## Check with 33 additional speakers

After selecting the decoder on the smaller validation set, we checked it on the more challenging [LibriSpeech test-other recordings](https://www.openslr.org/12/). The sample includes every one of the 33 speakers in this split. Within each speaker we sorted utterance IDs and took the clips at zero-based indices floor(n/4) and floor(3n/4). The 66 clips contain 1,210 reference words. We used the same production decoder, automatic language selection, computer and scoring routine as above. [Exact clip IDs](speech-accuracy-test-other.txt).

| Local speech model | Earlier decoder | Revised final decoder | Total decode time, earlier → revised |
| --- | --- | --- | --- |
| Base | 171 errors, 14.13% WER | 148 errors, 12.23% WER | 5.46 s → 7.15 s |
| Small | 129 errors, 10.66% WER | 121 errors, 10.00% WER | 15.55 s → 16.92 s |

Small made fewer word errors and took longer. These are read-English samples from audiobooks. They do not establish an error rate for other languages, overlapping speakers or a particular microphone.
