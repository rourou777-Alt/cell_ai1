"""Parse line-delimited JSON events emitted by the simulation."""

import json
from collections import Counter
from pathlib import Path


def parse_events(path: str | Path) -> list[dict]:
    events = []
    with Path(path).open(encoding="utf-8") as log:
        for line_number, line in enumerate(log, start=1):
            if not line.strip():
                continue
            try:
                events.append(json.loads(line))
            except json.JSONDecodeError as error:
                raise ValueError(f"Invalid JSON at line {line_number}: {error}") from error
    return events


def summarize(events: list[dict]) -> dict:
    counts = Counter(event.get("event", "unknown") for event in events)
    progress = sum(event.get("progress_added", 0.0) for event in events)
    return {"event_counts": dict(counts), "total_progress": progress}
