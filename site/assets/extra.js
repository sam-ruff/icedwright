// Code blocks that overflow scroll sideways, so keyboard users need to be able to focus them.
function focusableCode() {
  for (const code of document.querySelectorAll(".md-typeset pre > code")) {
    code.setAttribute("tabindex", "0");
  }
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", focusableCode);
} else {
  focusableCode();
}
