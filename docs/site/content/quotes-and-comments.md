---
title: quoting and commenting
description: Point at the thing instead of describing it.
---

"The second button under the header, no, the other one." Skip that. Select the thing, type what you want, and send it. Your agent gets the location and your words together.

## add

1. Select lines in a file, or mark part of an [image, PDF](images-and-pdfs), [web page](browser#annotate) or [simulator](simulator#send).
2. Click **Comment**. For an image, page or simulator, your mark opens the comment at once.
3. Type your note and press `Enter`.

**Ask** puts the selected text in the orchestrator's prompt box instead, ready for your question. Selecting text in a plan opens a comment straight away.

![A comment being written under a line of a file](shots/comment)

In a file, you can also point at a line and click **+**, or drag it to cover a range. The comment sits under its line until you send or delete it.

In [Changes](files#reviewing-every-uncommitted-change), click the **+** beside a line of the diff. A comment on a removed line says so when you send it.

Selecting text in a terminal copies it instead.

## send

Comments wait until you're ready. **Comments** in the file column lists every unsent one in the space, from files, diffs and panes. Click one to go to it.

**Send all** sends the list as one message. Its button names the agent. If canopy cannot tell which you mean, pick one from the list it opens.

To choose who a file's comments go to, open the file's **⋯** menu.

A file selection arrives like this:

```text
@src/api/login.rs
> if password.is_empty() {
>     return Err(AuthError::EmptyPassword);
> }

Please keep this check before the database lookup.
```

Images arrive with their region, PDFs with their page number, and web pages with the address and element.

## changes

Comments follow their quoted text as a file is edited, and drop away if that text is gone. Comments on a diff stay. Plans are stricter: any change to a plan clears its comments.
