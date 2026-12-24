# Images and PDFs

Image and PDF panes bring reference material onto the canvas: a screenshot from a bug report, a design mock, an API spec, a paper. Their main job is to let you point agents at a precise part of them, a region of an image or a passage of a PDF, instead of describing it.

Open either with **Open file** on the toolbar, `Cmd+O` (`Ctrl+O` on Linux and Windows), or by dragging the file onto the canvas. Click the file in the [Files panel](Files-Panel) or choose **Open as tab** to use the same viewer in the dock.

On macOS, choose **Open in Preview** in the helper bar to open the original file in Apple Preview.

## Images

Image panes show PNG, JPEG, GIF, WebP, BMP and TIFF files. A new pane keeps the image's proportions and shrinks large images to fit the visible canvas at 100% canvas zoom. Small images keep their original pixel size at 100%, with extra space when the pane reaches its minimum size. Reopening an existing pane keeps its size.

Canvas zoom scales the fitted image and the pane together, so the image keeps the same position and proportions within the pane.

### Quote part of an image

1. Drag a box over the part you want, at least 4 by 4 pixels of the source image.
2. Click the quote icon that appears.
3. Pick an agent in the [quote menu](Quotes).

Canopy saves the cropped region to a temporary file and gives the agent both the original path and the crop, so it can look at exactly what you selected.

To quote the whole image, click **Quote image** in the helper bar, or select the pane and press `q` in canvas mode.

The image helper bar also has **Connect** and **Close**.

## PDFs

![A PDF pane with highlighted text](images/images-and-pdfs-1.png)

PDF panes let you read, search, highlight and quote a document. A new pane uses the first page's proportions to fit the visible canvas at 100% canvas zoom. The PDF starts in fit-width mode, which adjusts the page when you resize the pane. Reopening an existing pane keeps its size.

Zooming the canvas scales the page with the pane, like a picture, so you see the same part of the PDF at any canvas zoom. During a gesture or ease, Canopy scales the page images it already has. Once the camera settles, it renders the visible pages at the new resolution and keeps the same page layout.

When a PDF pane moves out of view, Canopy releases its rendered page images to save memory. They render again when the pane returns; its reading position stays in place. Within a pane, only the pages on screen keep their full pixels, on the graphics card. The three pages on each side wait compressed. A page of text or line art unpacks in a few milliseconds as it scrolls into view. A scanned or photo page takes longer, so Canopy unpacks it in the background while it is still one page away.

### Find text

1. Click **Find** in the helper bar, or press `/` with the pane selected.
2. Click the PDF so it has the keyboard.
3. Type what you are looking for.

### Select a passage

Enter the canvas pane with a double-click, or go to the PDF tab in the Files
panel. Double-click a word or drag across a passage. A small bar appears beside
the selection after you release the mouse.

| Action | What it does |
|---|---|
| **Highlight** (`m`) | Save the highlighted passage. Add a note in its comment card if you want to explain what to look at. |
| **Quote to agent** (`q`) | Send the text to the first running agent wired to this PDF, with the file and page number. |
| **Copy** (`Cmd+C`, `Ctrl+C` on Linux and Windows) | Copy the text to the clipboard. |

Click elsewhere in the PDF or press Escape to clear the selection. To send
several comments together, add a note to each highlighted passage with Enter,
choose the recipient in the PDF header, then click **Send all**. The count beside it
is how many comments go. With none yet, the button stays dim. A PDF in the Files
panel shows this strip only once it has a comment.

The selected passage stays highlighted on the pane, so you can mark a spec as you read it and send several comments together. A comment includes the PDF name, page number and selected text. Canopy stores comments with the PDF target, not inside the PDF. See [Comments](Comments) for recipient choices and the message format.

Existing PDF highlights stay visible when you first reopen a pane. Canopy carries each one forward as an empty-note comment.

### Move around

- Double-click the PDF to enter it, then scroll with the wheel or two fingers. Click empty canvas or another pane to leave it. Until you enter it, scrolling over the PDF pans the canvas.
- Click **Zoom out**, **Reset zoom**, or **Zoom in** to change the PDF zoom. Reset returns the page to fit the pane's width.
- Click **Previous page** or **Next page**, or press `[` and `]` with the pane selected.
- Click **Clear highlights**, or press `Shift+M`, to remove every PDF comment and highlight. The button shows only when there are some.

The PDF helper bar also has **Connect** and **Close**.

### Keys

With a PDF pane selected in canvas mode:

| Key | Action |
|---|---|
| `/` | Turn **Find** on or off. |
| `m` | Highlight a selection, or turn **Highlight text** mode on or off. |
| `[` / `]` | Previous / next page. |
| `Shift+M` | Clear all PDF comments and highlights. |

## What agents can read

An agent that reads an image pane with `canopy pane read` gets its path and pixel size, so it can open the file itself. For a PDF pane, it gets the path, the page count and the text with page numbers. See [Agent Pane Commands](Agent-Pane-Commands#read-a-pane).

## Troubleshooting

- **No quote icon appears after selecting a region.** The region is too small. Drag a box at least 4 by 4 pixels of the source image.
- **Typing does not search the PDF.** Click **Find**, then click the PDF itself before typing.
- **A toast says "The PDF is password protected".** Canopy cannot open password-protected PDFs.

## See also

- [Point Agents at Things](Point-Agents-at-Things): quotes from every pane kind, with examples.
- [Quotes](Quotes): the quote menu and formats.
