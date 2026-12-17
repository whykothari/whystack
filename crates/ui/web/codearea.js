import { el } from "./dom.js";
import { colorArea, languageOf } from "./highlight.js";

const ACE = "vendor/ace/";
const MODES = { toml: "toml", json: "json", yaml: "yaml", md: "markdown", sh: "sh", py: "python", js: "javascript" };
let loading = null;

function script(src) {
  return new Promise((resolve, reject) => {
    document.head.append(el("script", { src, onload: resolve, onerror: () => reject(new Error(`cannot load ${src}`)) }));
  });
}

function loadAce() {
  loading ??= script(`${ACE}ace.js`).then(() => {
    const { ace } = window;
    ace.config.set("useStrictCSP", true);
    ace.config.set("basePath", ACE);
    ace.define("ace/theme/whystack", ["require", "exports"], (require, exports) => {
      exports.isDark = false;
      exports.cssClass = "ace-whystack";
      exports.cssText = "";
    });
    document.head.append(el("link", { rel: "stylesheet", href: `${ACE}ace.css` }));
    return ace;
  });
  return loading;
}

function mount(ace, box, area, path) {
  const language = languageOf(path);
  const holder = el("div", { className: `ace-holder lang-${language ?? "text"}` });
  box.querySelector(".code-colors")?.remove();
  box.classList.remove("plain");
  box.classList.add("ace");
  box.append(holder);
  const editor = ace.edit(holder, {
    value: area.value,
    mode: `ace/mode/${MODES[language] ?? "text"}`,
    theme: "ace/theme/whystack",
    minLines: 8,
    maxLines: 32,
    wrap: true,
    indentedSoftWrap: false,
    useWorker: false,
    showPrintMargin: false,
    showFoldWidgets: false,
    displayIndentGuides: false,
    tabSize: 2,
    useSoftTabs: true,
    enableKeyboardAccessibility: true,
    textInputAriaLabel: area.ariaLabel ?? "",
  });
  let quiet = false;
  editor.session.on("change", () => {
    if (quiet) return;
    area.value = editor.getValue();
    area.dispatchEvent(new Event("input"));
  });
  area.addEventListener("input", () => {
    if (editor.getValue() === area.value) return;
    quiet = true;
    editor.setValue(area.value, -1);
    quiet = false;
  });
  editor.commands.addCommand({
    name: "save",
    bindKey: { win: "Ctrl-S", mac: "Command-S" },
    exec: () => {
      area.dispatchEvent(new KeyboardEvent("keydown", { key: "s", metaKey: true, ctrlKey: true, cancelable: true }));
    },
  });
  area.focus = () => editor.focus();
}

export function codeArea(area, path) {
  const shown = colorArea(area, path);
  const box = shown === area ? el("div", { className: "code-box plain" }, area) : shown;
  if (window.ace) mount(window.ace, box, area, path);
  else loadAce().then((ace) => mount(ace, box, area, path)).catch(() => {});
  return box;
}
