---
title: quotes and comments
description: Point at the thing instead of describing it.
---

"The second button under the header, no, the other one." Skip that. Select the thing, type what you want, and send it. Your agent gets the location and your words together.

## add

1. Select lines in a file, or mark part of an [image, PDF](images-and-pdfs), [web page](browser#annotate) or [simulator](simulator#send).
2. Click the quote button beside the selection, then **Add comment**.
3. Type your note and press `Enter`.

![A selected line in a file with the quote button beside it](shots/quote)

In the file editor, you can also click the **+** beside a line number, or drag it to cover a range.

In [Changes](files#review), click the **+** beside a line of the diff. A comment on a removed line says so when you send it.

Selecting text in a terminal copies it instead.

## send

Comments wait until you're ready. Choose an agent in the pane's header, then click **Send all**. If only one agent is running, it's already chosen.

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
