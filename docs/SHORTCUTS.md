# Keyboard shortcuts

Most action shortcuts can be rebound in `~/.config/quickt/config.toml` (`[keys]`); changes
apply within about a second. The in-app `F1` / `Ctrl+/` overlay shows the current
bindings. A few keys are fixed UI behavior rather than configurable actions: `Super+Space`
(summon key set by `install.sh`), Lookup `Enter`/arrow/PageUp/PageDown navigation, the
prompt term-rail `Enter`, and paste (`Ctrl+V`).

## Global

| Keys | Action |
|---|---|
| `Ctrl+1` | Lookup |
| `Ctrl+2` | Sketch |
| `Ctrl+3` | Reference board |
| `Ctrl+4` | Prompt Architect |
| `Ctrl+Tab` | Next mode |
| `Ctrl+K` | Actions for the current view |
| `Escape` | Back / clear focus / close overlay / dismiss QuickT |
| `F1` or `Ctrl+/` | Keyboard cheat sheet |
| `Ctrl+Shift+C` | Copy the compiled prompt as Markdown |
| `Ctrl+Shift+I` | Copy the sketch as PNG |
| `Ctrl+E` | Export the prompt folder |

## Lookup

| Keys | Action |
|---|---|
| Type | Search |
| `Up` / `Down`, `PageUp` / `PageDown` | Move through results |
| `Enter` | Copy the selected term |
| `Ctrl+Enter` | Copy the selected term with its definition |
| `Ctrl+P` | Pin / unpin the term into the current prompt |
| `Ctrl+N` | Add your own term |
| `Ctrl+U` | Review knowledge-base updates |
| `Ctrl+O` | Open the selected term/reference source |
| `Ctrl+A` | Select all in the search field |
| `Escape` | Clear / close / back |

## Sketch

| Keys | Action |
|---|---|
| `V` | Select / move |
| `H` | Hand (pan) |
| `D` or `P` | Freehand draw |
| `E` | Eraser |
| `R` | Rectangle |
| `B` | Solid block |
| `O` | Ellipse |
| `A` | Arrow |
| `L` | Line |
| `T` | Text |
| `N` | Sticky note |
| `I` | Colour picker (pick from a shape) |
| `1`–`9` | Colours: white, grey, red, orange, yellow, green, blue, violet, pink |
| `[` / `]` | Smaller / larger stroke or text |
| `F` | Cycle fill: none / tint / solid |
| `Ctrl+D` | Duplicate selection |
| `Delete` / `Backspace` | Delete selection |
| `Ctrl+Z` / `Ctrl+Shift+Z` or `Ctrl+Y` | Undo / redo |
| `Ctrl+A` | Select all shapes |
| `Ctrl+Shift+Backspace` | Clear canvas (undoable) |
| `Shift+1` | Zoom to fit |
| `Shift+0` | Zoom to 100% |
| `Ctrl+Equals` or `Ctrl+Plus` / `Ctrl+Minus` | Zoom in / out |
| `Enter` | Finish editing text / notes |

Space-drag or wheel pans; `Ctrl`+wheel zooms; `Shift` constrains drawing.

## Reference board

| Keys | Action |
|---|---|
| `Ctrl+F` | Search references |
| `Left` / `Right` / `Up` / `Down` | Move reference focus in Grid / Carousel |
| `Ctrl+C` | Copy the selected reference image (original pixels) |
| `Ctrl+B` | Attach / detach the selected reference to the prompt |
| `G` | Tidy references into a grid (Canvas) |
| `Enter` | Enlarge or close the selected image in Carousel, edit notes in Canvas |
| `Esc` | Close the enlarged image or hover preview |
| `Delete` / `Backspace` | Remove the selected reference (undoable) |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo reference removal and metadata edits |
| `Ctrl+V` | Paste an image, image URL or absolute file path |
| `Escape` | Clear search / leave a folder / deselect / back |

In Grid and Carousel, use `Tab` / `Enter` for toolbar controls and the inspector. Dropping
or pasting images into a folder puts them in that folder.

## Prompt Architect

| Keys | Action |
|---|---|
| `Alt+1` | Write freely |
| `Alt+2` | Structured sections |
| `Alt+3` | Critique |
| `Alt+4` | Compile & export |
| `Ctrl+N` | New prompt from a template |
| `Ctrl+O` | Open drafts |
| `Ctrl+T` | Add sections from another template |
| `Ctrl+Shift+Enter` | Sort freeform writing into sections |
| `Ctrl+J` | Find a term to insert at the cursor |
| `Alt+Up` / `Alt+Down` | Previous / next section (Structure) |
| `Alt+Shift+Up` / `Alt+Shift+Down` | Move section up / down (Structure) |
| `Alt+X` | Skip / unskip the active section (Structure) |
| `Alt+H` | Explain the active section (Structure) |
| `Ctrl+Shift+R` | Copy an AI review request for your own agent |
| `Ctrl+E` | Export `prompt.md` + sketch + references |
| `Escape` | Close an overlay / leave editing |

Inside the term rail, `Ctrl+J` focuses the term search and `Enter` inserts the selected
term at the cursor; `Ctrl+Shift+Enter` structures freeform notes. In Critique, `Down`/`J`,
`Up`/`K` move through findings and `Enter` jumps to the related section.
