# Diagrams and charts

Write a ```` ```mermaid ```` block and Notati draws it.

## Flowchart

```mermaid
flowchart LR
    Idea[Idea] --> Draft[Draft]
    Draft --> Review{Ready?}
    Review -->|yes| Publish([Publish])
    Review -->|no| Draft
```

## Sequence

```mermaid
sequenceDiagram
    actor You
    participant Notati
    participant Disk
    You->>Notati: type a note
    Notati->>Disk: save after 0.4 s
    Disk-->>Notati: saved
    Notati-->>You: "Saved"
```

## Pie chart

```mermaid
pie title Where the week went
    "Writing" : 42
    "Reading" : 28
    "Meetings" : 18
    "Email" : 12
```

## Bar and line chart

```mermaid
xychart-beta
    title "Notes written per month"
    x-axis [Jan, Feb, Mar, Apr, May, Jun]
    y-axis "Notes" 0 --> 60
    bar [12, 18, 25, 31, 44, 52]
    line [12, 18, 25, 31, 44, 52]
```

## Timeline

```mermaid
gantt
    title Release plan
    dateFormat YYYY-MM-DD
    section Build
    Editor      :done,   a1, 2026-11-01, 10d
    Search      :active, a2, after a1, 7d
    section Ship
    Testing     :        a3, after a2, 5d
    Release     :milestone, after a3, 0d
```

## Mind map

```mermaid
mindmap
  root((Notati))
    Write
      Markdown
      Rich text
    Read
      Math
      Diagrams
    Find
      Search
      Arabic
```

## Quadrant

```mermaid
quadrantChart
    title Effort and value
    x-axis Low effort --> High effort
    y-axis Low value --> High value
    quadrant-1 Plan
    quadrant-2 Do now
    quadrant-3 Skip
    quadrant-4 Delegate
    Search: [0.3, 0.8]
    Sync: [0.8, 0.7]
    Themes: [0.2, 0.3]
    Export: [0.6, 0.35]
```

## State

```mermaid
stateDiagram-v2
    [*] --> Clean
    Clean --> Edited: type
    Edited --> Saving: pause
    Saving --> Clean: written
    Saving --> Failed: disk error
    Failed --> Saving: retry
```
