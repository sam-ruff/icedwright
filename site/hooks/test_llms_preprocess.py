from llms_preprocess import preprocess

TABS = (
    '<div class="tabbed-set tabbed-alternate" data-tabs="1:2">'
    '<input checked="checked" id="__tabbed_1_1" name="__tabbed_1" type="radio" />'
    '<input id="__tabbed_1_2" name="__tabbed_1" type="radio" />'
    '<div class="tabbed-labels"><label for="__tabbed_1_1">Linux</label>'
    '<label for="__tabbed_1_2">Windows</label></div>\n'
    '<div class="tabbed-content">\n'
    '<div class="tabbed-block">\n<p>one</p>\n</div>\n'
    '<div class="tabbed-block">\n<p>two</p>\n</div>\n'
    "</div>\n</div>"
)


def test_each_label_becomes_a_bold_line_in_its_block():
    out = preprocess(TABS, "guides/running-in-ci/index.md")
    assert "tabbed-labels" not in out
    linux = out.index("<strong>Linux</strong>")
    windows = out.index("<strong>Windows</strong>")
    assert linux < out.index("<p>one</p>") < windows < out.index("<p>two</p>")


def test_two_tab_sets_keep_their_own_labels():
    out = preprocess(TABS + TABS.replace("Linux", "Bash").replace("Windows", "PowerShell"), "x.md")
    assert [out.index(s) for s in ("Linux", "Windows", "Bash", "PowerShell")] == sorted(
        out.index(s) for s in ("Linux", "Windows", "Bash", "PowerShell")
    )


def test_a_page_without_tabs_is_unchanged():
    html = "<h1>Time</h1><p>No tabs here.</p>"
    assert preprocess(html, "guides/time/index.md") == html
