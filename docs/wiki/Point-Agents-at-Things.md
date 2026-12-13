# Point Agents at Things

When a bug is easier to point at than describe, add a comment to the relevant pane. Canopy stores the note with a typed anchor, so the agent receives the location and your words together. Comments stay available while you review them, then you choose a running agent and send one comment or the full set. See [Comments](Comments) for persistence and delivery details.

## Start and send a comment

1. Open or select the pane that contains the relevant file, page or screen.
2. Select text, drag a region, or use **Annotate** to pick an element on a browser or mark up a simulator screen.
3. Choose **Add comment** when the selection menu appears. Type the note in the shared card and press `Enter` to add it.
4. In the pane's comment header, choose a running agent when needed, then use **Send comment** or **Send all**. The number beside **Send all** counts the comments it sends.

Canopy keeps text selections highlighted while the card has focus. You can edit a saved comment, delete it or send it on its own. A sole running agent is selected automatically. With multiple candidates, the header lists agents wired to the pane first, followed by other running agents.

## What the agent receives

The message uses the target and anchor, followed by the note. Text selections use the path or URL and the selected passage. Canopy does not display byte offsets as line numbers:

```text
@src/api/login.rs
> if password.is_empty() {
>     return Err(AuthError::EmptyPassword);
> }

Please keep this check before the database lookup.
```

An image or simulator region gives the source and its coordinates:

```text
@designs/checkout.png region 120,340 480x96

Make the total easier to scan.
```

A PDF passage includes its page and selected text:

```text
@specs/payments-api.pdf page 12
> Refunds must be issued within 30 days of the original charge.

Use this limit in the retry flow.
```

Browser comments identify the URL and selected element. Canopy attaches the annotated still for browser comments when one is available; a simulator annotation sends the marked screenshot itself. See [Browser Pane](Browser-Pane#annotate), [Images and PDFs](Images-and-PDFs) and [Simulator Devices](Simulator-Devices#annotate) for the tools in each pane.

## A complete loop: fix a UI bug

1. An agent runs the dev server and opens it beside itself: `canopy pane new browser localhost:3000 --wire`.
2. Click **Annotate**, select the broken element, then add a note such as `This overflows on narrow screens`.
3. Check the recipient in the comment header and click **Send all**.
4. After the agent changes the page, reload the browser pane or ask it to take a screenshot with `canopy pane shot`.

## See also

- [Quotes](Quotes): the selection menu and quick ways to start a comment.
- [Comments](Comments): anchors, storage, recipient selection and delivery.
- [Let Agents Show You](Let-Agents-Show-You): open and inspect a running app.
