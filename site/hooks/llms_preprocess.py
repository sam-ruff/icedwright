"""Keeps tab labels in the Markdown export that the llmstxt plugin writes for agents.

Zensical calls `preprocess` on each page's HTML before converting it to Markdown, and only for
that export, so the HTML pages keep their tabs. Each tab's label becomes a bold line at the top
of its block, because the conversion otherwise drops the labels.
"""

import re

_LABELS = re.compile(r'<div class="tabbed-labels">(.*?)</div>', re.DOTALL)
_LABEL = re.compile(r"<label[^>]*>(.*?)</label>", re.DOTALL)
_BLOCK = re.compile(r'<div class="tabbed-block">')


def preprocess(html: str, output: str) -> str:
    del output
    result = []
    position = 0
    for labels in _LABELS.finditer(html):
        result.append(html[position : labels.start()])
        names = [name.strip() for name in _LABEL.findall(labels.group(1))]
        position = labels.end()
        for name in names:
            block = _BLOCK.search(html, position)
            if block is None:
                break
            result.append(html[position : block.end()])
            result.append(f"<p><strong>{name}</strong></p>")
            position = block.end()
    result.append(html[position:])
    return "".join(result)
