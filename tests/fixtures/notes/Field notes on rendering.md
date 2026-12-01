# Field notes on rendering

Markdown in Notati renders **natively on the GPU**: *emphasis*, ~~strike~~, `inline code`, and [links](https://github.com/anomalyco/rune).

## A table

| Feature | Status | Notes |
|:--------|:------:|------:|
| Tables | done | aligned columns |
| Code | done | 80 languages |
| Math | done | $e^{i\pi} + 1 = 0$ |

## Tasks

- [x] Write the parser
- [ ] Ship the app
- [ ] Tell a friend

## Code

```rust
fn main() {
    let notes = std::fs::read_dir("notes").unwrap();
    println!("{} notes", notes.count());
}
```

## Math

The area of a circle is $A = \pi r^2$, and a sum:

$$
\sum_{k=1}^{n} k = \frac{n(n+1)}{2}
$$

## A diagram

```mermaid
flowchart LR
    A[Write] --> B{Saved?}
    B -->|yes| C([Read])
    B -->|no| A
```

> A quote, to close: plain files outlive every app.
