# Writing a QuickT notebook

Start with [notebook.md](examples/notebook.md). On GitHub, open that file and download the raw Markdown. Replace the sample rows with your own terms. Save as UTF-8 with the `.md` extension and drag it into Lookup. You can also select **Import**.

## A table for complete entries

| Term | Definition | Example | Category |
| --- | --- | --- | --- |
| Rhythm marker | A cue for a beat in a sequence. | Put a marker on each beat. | Motion |
| Ink trail | A fading trace that follows a moving brush. | | Drawing |

Keep the header and separator. Give each term one row. Term and Definition are required. Example and Category can be empty. Keep the empty cells between pipes so the columns stay aligned.

## A list for quick capture

Copy the text inside the code block without the fence lines.

```md
## Drawing

- **Ink trail**: A fading trace that follows a moving brush.
- Brush taper — A gradual reduction in stroke width.
```

The section heading supplies the category. A definition list works too.

```md
## Motion

Rhythm marker
: A cue for a beat in a sequence.
```

## Review and save

1. Check the terms and edit the wording in place. Expand a row to see the full definition, example and category.
2. Check inferred pairs individually. QuickT leaves uncertain matches unchecked. Existing terms and aliases are skipped. If two rows disagree, rename or exclude one.
3. Press **Ctrl+Enter** to import the ready rows. Open a result to see its source file and line or PDF page. A reimport skips existing names.

QuickT ignores fenced code and YAML front matter. Split large notebooks at 250 entries or 1 MiB of Markdown. Text PDFs require Poppler. Scans need OCR before import.

For a single entry, choose **New note**. Add alternate names separated by commas. The example can be a sentence you would actually send to an agent. Search can use that wording later.
