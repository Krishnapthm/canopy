# Quotes

A quote is a quick way to start a comment on a precise part of a pane. Use it when a line, passage or image region is easier to point at than to describe. The quote menu now opens the shared comment editor; it does not choose an agent or send text by itself. [Comments](Comments) explains saving and sending.

## Start a comment from a selection

1. Select text in a Markdown preview. The quote icon appears beside the selection. In the Files editor, finish selecting text to open the shared card directly.
2. In a preview, click the icon, then choose **Add comment**.
3. Type the note in the shared card. Press `Enter` to add it, or use the card's send button to send it.

Canopy keeps the selected text highlighted with an accent underline while the card has focus. Added comments remain on the target until you send or delete them. Use the pane's shared header to choose a running agent and send the full set. See [Comments](Comments#sending) for recipient rules and message format.

## Other pane anchors

| Pane | Start a comment |
|---|---|
| Image | Drag over a region, or choose **Comment on image** in the helper bar for the full image. |
| PDF | Select a passage and choose **Highlight** to save the mark. Add a note in its comment card. |
| Browser | Click **Annotate**, then choose an element, text range or page region with **Select**. |
| Simulator | Click **Annotate**, then draw with **Pen**, **Box** or **Text** and **Send** the marked screenshot. It is not stored as a comment. |
| Terminal | Selecting text copies it. Terminal text does not open a quote menu. |

The anchor and note are stored as a comment. Browser comments can include the annotated still; image-region comments keep their pixel rectangle. [Images and PDFs](Images-and-PDFs), [Browser Pane](Browser-Pane#annotate) and [Simulator Devices](Simulator-Devices#annotate) describe those controls.

## Send a PDF quote

Connect the PDF to an agent, select a passage, and choose **Quote to agent**.
Canopy sends the text to the first running agent on the PDF's wires. See
[Select a passage](Images-and-PDFs#select-a-passage) for the controls.

```text
@docs/spec.pdf page 2
> Retry once after reconnecting.
```

## See also

- [Point Agents at Things](Point-Agents-at-Things): examples from each pane kind.
- [Comments](Comments): persistence, anchors and delivery.
- [Concepts](Concepts#quotes-pointing-at-things): where quotes fit among Canopy's ideas.
