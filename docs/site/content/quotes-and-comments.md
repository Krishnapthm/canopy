---
title: quotes and comments
description: Point at the thing instead of describing it.
---

"The second button under the header, no, the other one." Skip that. Select the thing, type what you want, and send it. Your agent gets the location and your words together.

## add

1. Select lines in a file, or mark part of an [image, PDF](images-and-pdfs), [web page](browser#annotate) or [simulator](simulator#send).
2. Choose **Add comment** if a menu appears.
3. Type your note and press `Enter`.

![The quote menu over selected lines in a file](shots/quote)

In the file editor, you can also click the **+** beside a line number, or drag it to cover a range.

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

Comments follow their quoted text as a file is edited, and drop away if that text is gone. Plans are stricter: any change to a plan clears its comments.
