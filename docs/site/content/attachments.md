---
title: attachments
description: Show the orchestrator a screenshot, a PDF or a log.
---

Press **+** in the chat input, drop files on it, or paste. A copied picture works, and so do files copied in Finder.

![A message with a PDF and a picture attached, and the reply](shots/attachments)

Each file waits as a card above your text. Click a card to open it, or its round button to remove it. The model gets the contents when you press `Enter`.

## brains

| Brain | Pictures | PDFs | Text files |
|---|---|---|---|
| Claude Code, Claude API | Yes | Yes | Yes |
| Codex | Yes, unless the model is text only | No | Yes |
| Other APIs | Yes, if the model can see | Only on `api.openai.com` | Yes |

If the brain cannot take a file, the message is not sent. A toast names the file and your draft stays.

## limits

- 20 files and 24 MB in one message.
- A PDF up to 20 MB and 100 pages.
- A picture up to 40 MB, scaled down to 2000 pixels.
- A text file up to 100 KB.

An API brain gets the whole conversation with every message. So 24 MB is also the most it holds in files: the oldest are dropped first. A message that fails is dropped with its files, and you can send it again.

## after a restart

The thread remembers where each file is, not what was in it. After you restart Canopy or [switch model](models#switch), attach a file again if the model still needs it.
