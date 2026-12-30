---
title: quoting and commenting
description: Attach notes to code, pages and images, and send them to an agent with their location.
---

A comment is a note attached to one spot, such as lines of a file, part of an image or PDF, or an element on a web page. canopy stores it apart from your files and sends it to an agent only when you say so, as plain text that names the spot.

![A comment being written under a line of a file](shots/comment)

## pointing at the thing you mean

In a file, select the text, click **Comment**, type your note and click **Add comment**. You can also click the **+** beside a line, or drag it to cover a range. In a plan, selecting text opens the comment straight away.

In [Changes](files#reviewing-every-uncommitted-change), click the **+** beside a line of the diff. A comment on a removed line says so when you send it.

Other panes have their own ways to mark a spot. See [images and PDFs](images-and-pdfs), [web pages](browser#commenting-on-a-page) and [visuals](visuals). A [simulator](simulator#sending-a-marked-up-screen) takes drawn marks and labels, which you send as a screenshot.

**Ask**, beside **Comment**, is for a question. It puts the selected text and its location in the [orchestrator](orchestrator)'s prompt box and saves no comment. Selecting text in a terminal copies it.

## when a comment reaches an agent

A comment waits until you send it, from its card, from **Send all** on its file or pane, or from the **Comments** list in the file column. The list gathers the unsent comments of the space, and clicking one takes you to it.

The message goes to the agent you picked. If you picked none, it goes to the only running agent, or to the only one [wired](wiring) to that pane. When canopy can't tell, you choose from a list. To change the agent, click its number beside **Send all**, or open a file's **⋯** menu and look under **Comments go to**. In the **Comments** list, use the arrow beside **Send all**.

Sending types the message into the agent's prompt and submits it, then removes the comments from canopy. A failed send keeps them. If the toast says the comment is in the prompt but not submitted, press `Enter` in that terminal.

A comment on a selection in a file arrives like this.

```text
@/Users/you/app/src/api/login.rs
> if password.is_empty() {
>     return Err(AuthError::EmptyPassword);
> }

Keep this check before the database lookup.
```

A comment on an image carries the region, one on a PDF the page, and one on a web page the address and element.

While a [plan is under review](plan-review), sending a comment on it answers the review with **Request changes**.

## what happens when the file changes

Unsent comments survive quitting canopy and restarting your Mac. A comment on selected text in a file follows that text as the file is edited. A comment on a line of a diff stays.

> **Careful:** A file comment is dropped once its quoted text is gone from the file. Any change to a plan clears all of its comments. Send what you want to keep before the text changes.

A comment on a web page can be opened only while a pane shows that page. Open the address again to get back to it.
