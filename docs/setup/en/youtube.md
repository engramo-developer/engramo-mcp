# Cards from a YouTube video

**Other languages:** [Español](../es/youtube.md) · [Українська](../uk/youtube.md) · [Русский](../ru/youtube.md)

Your AI assistant can turn a YouTube video into a deck of clip cards. Each card plays its own short
piece of the video, with the phrase on the front, the translation on the back and a small dictionary of
the key words. You learn the phrases from real speech, with the real voice and timing.

## How it works

1. **Captions.** The most reliable way, for every assistant: paste the captions. On YouTube, open the
   video description and click **Show transcript**, then copy the text. An `.srt` or `.vtt` file works
   too. Assistants that can watch videos (for example Gemini) may write the captions from just the
   link, but not always (for example, they may refuse songs).
2. **Pick the lines.** The assistant shows you a numbered list of clips (`#3  0:41–0:44  ...`). Answer
   with "all", numbers ("1–12, 20"), a time range ("2:00–5:30") or a wish ("only the useful phrases").
3. **Translation and dictionary.** The assistant translates only the clips you picked.
4. **Deck.** A new private catalog appears in your account, ready to study on <https://study.engramo.app>
   and in the mobile app.

**Tip:** for songs or longer pieces, ask for "one card per sung line" (or "per phrase"): the assistant joins neighbouring clips into one, using the first clip's start and the last clip's end. Auto-captions break lines mid-phrase, so cards follow caption boundaries: ask per line or per phrase, not whole verses.

**Note:** some AI assistants refuse to work with song lyrics. If yours does, try another assistant, or use a video with speech (an interview, a film scene, a vlog).

Clip times always come from the captions, so a clip plays exactly that line. You can fine-tune a clip's
start and end later in the web app's card editor.

**Limits:** the video must allow embedding. A deck holds up to 200 clips per step (the assistant adds
the rest in a second step). YouTube decks count towards your plan: Free 5 in total, Basic 30 a month,
Pro 100 a month. Ask "How much of my EngrAmo plan have I used?" to check.

## Ready-to-paste prompts

### 1. With pasted captions (works everywhere)

```text
Make an EngrAmo deck from https://www.youtube.com/watch?v=<id>
The video is in Spanish; translate it into English. Here is the transcript:
<paste the transcript or the .srt text>
```

### 2. Just the link (may work with assistants that watch videos)

```text
Make an EngrAmo deck from this video: https://www.youtube.com/watch?v=<id>
I'm learning Spanish and I speak English. Write the captions yourself, show me the numbered clips,
and let me pick the ones to keep.
```

### 3. Only part of the video

```text
Make an EngrAmo deck from https://youtu.be/<id>, only from 2:00 to 5:30.
Spanish → English. Show me the clips first.
```

### 4. Only the useful phrases

```text
From this video https://youtu.be/<id>, make an EngrAmo deck "Spanish small talk" with only the phrases
I can use in everyday conversation. Skip greetings to the audience and filler. Suggest the clips, and
wait for my OK before translating.
```

Works the same for songs ("only the chorus"), film scenes or interviews.

### 5. The `create_youtube_deck` prompt

If your app has a prompt picker (a `/` menu or a "prompts" button), choose `create_youtube_deck` and
fill in `video`, plus optionally `from`, `to`, `front_language` and `back_language`. Otherwise type:

```text
Use the create_youtube_deck prompt: video="https://youtu.be/<id>", front_language="es", back_language="en"
```

### 6. Start learning the deck

```text
Add all cards from my new YouTube deck to my learning queue and turn on shadowing for it.
```

Shadowing lets you repeat each clip out loud in the app's Shadowing tab.

[Back to the setup guides](README.md)
