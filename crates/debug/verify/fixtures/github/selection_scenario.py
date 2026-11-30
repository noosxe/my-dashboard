"""docs/0087: the PR the selection receipt drags across.

Its description holds every element of docs/0087 §5, a comment follows it
(a second body for a drag to run into), and the Files tab has a review
thread with a suggestion between diff lines.
"""

SELECTION_PR = 122
THREAD_PATH = "crates/manifest/src/parser.rs"

DESCRIPTION = """## Selecting text

The loader reads each entry in order
and stops at the first bad one.\\
This line follows a hard break.

Some *emphasis*, some ~~struck~~ text, `inline_code()`, a [grammar link](https://example.com/grammar), https://example.com/autolink, a reference to #101 and an image: ![manifest diagram](https://example.com/diagram.png)

- outer item
  - nested item
- second item

1. first step
2. second step

- [x] done task
- [ ] open task

```rust
fn load(path: &Path) -> Result<Manifest> {
    let text = read(path)?;
    if text.is_empty() {
        return Err(Error::Empty);
    }
    parse_manifest(&text)
}
```

> A quoted line.

> [!WARNING]
> Back up the manifest first.

| Field | Type | Meaning |
|---|---|---|
| `name` | string | the entry's name |
| `size` | integer | size in bytes |

---

Closing line after the rule.
"""

COMMENT = """A second body starts here.

It has two paragraphs."""

THREAD = """Keep the error's span:

```suggestion
    let entries = tolerant(tokens)
        .map_err(|e| e.at_span(input))?;
```

The rest reads well."""


def selection_pr(line):
    return line.pull_request(
        SELECTION_PR,
        "Docs: describe how the loader reads entries",
        body=DESCRIPTION,
        changedFiles=2,
        files={"totalCount": 2},
        commits=line.commits(1),
        comments={"totalCount": 1, "nodes": [line.comment(1, "reviewer-a", COMMENT, 20)]},
    )


def selection_threads(line):
    return [line.thread(1, THREAD_PATH, 11, 18, THREAD)]
