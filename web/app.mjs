import { orders, paidItems, summary } from "./orders.mjs";
import { records, follow, splitSpan, sample } from "./model.mjs";

const $ = (id) => document.getElementById(id);
const users = {
  users: [
    { name: "Ada", active: true },
    { name: "Lin", active: false },
    { name: "Max", active: true },
  ],
};
const examples = [
  ['.users[] | select(.active == "true") | .name', users],
  [".users[] | select(.active == true) | .name", users],
  [
    ".orders[] | .items[] | .price * .qty",
    {
      orders: [
        {
          items: [
            { price: 12, qty: 3 },
            { price: 24, qty: 2 },
          ],
        },
        { items: [{ price: 8, qty: 6 }] },
      ],
    },
  ],
  [".users[] | select(.enabled) | .name", users],
  [paidItems, orders],
  [summary, orders],
];
const pretty = (value) => JSON.stringify(value, null, 2);
let report, rows, input, stage, path, worker, timer;
let page = 0;
const pageSize = 8;
function node(tag, text = "", style = "") {
  const n = document.createElement(tag);
  n.textContent = text;
  n.className = style;
  return n;
}
function button(label, action, active = false) {
  const b = node("button", label);
  b.onclick = action;
  b.setAttribute("aria-current", active);
  return b;
}

function paintJSON(target, text) {
  target.replaceChildren();
  if (text.length > 50000) {
    target.textContent = text;
    return;
  }
  let offset = 0;
  for (const m of text.matchAll(
    /"(?:\\.|[^"\\])*"|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null/g,
  )) {
    const end = m.index + m[0].length;
    const kind = m[0][0] !== '"' ? "val" : /^\s*:/.test(text.slice(end, end + 40)) ? "key" : "str";
    target.append(text.slice(offset, m.index), node("span", m[0], kind));
    offset = end;
  }
  target.append(text.slice(offset));
}
function fitFilter() {
  const field = $("filter"),
    paint = $("filterPaint");
  const holder = field.parentElement;
  const old = field.scrollTop;
  holder.style.height = "auto";
  holder.style.height = Math.min(280, Math.max(64, paint.scrollHeight + 2)) + "px";
  field.scrollTop = old;
  const active = paint.querySelector("mark");
  if (active) {
    const top = active.offsetTop,
      bottom = top + active.offsetHeight;
    if (top < old || bottom > old + field.clientHeight) field.scrollTop = Math.max(0, top - 14);
  }
  paint.scrollTop = field.scrollTop;
}
function paintFilter() {
  const text = $("filter").value;
  if (!report) {
    $("filterPaint").textContent = text;
    fitFilter();
    return;
  }
  const [before, active, after] = splitSpan(text, report.stages[stage]);
  $("filterPaint").replaceChildren(before, node("mark", active), after);
  fitFilter();
}
function preview(value) {
  if (value === undefined) return "Sample omitted";
  return JSON.stringify(value).slice(0, 180);
}
function recordPreview(value) {
  if (!Array.isArray(value)) return preview(value);
  return `Array[${value.length}]  ${preview(value)}`;
}
function source(row) {
  return stage === 0 ? input : sample(report, stage - 1, row.input);
}
function result(row) {
  return sample(report, stage, row.output);
}

function go(id, row = path[id]) {
  if (!rows[id]) return;
  stage = id;
  if (!row) path = [];
  page = Math.max(0, Math.floor(rows[id].indexOf(row) / pageSize));
  render();
}
function choose(id, row) {
  if (path[id] !== row) path = follow(rows, id, row);
  go(id);
}
function pipeline() {
  const current = report.stages[stage];
  $("step").textContent = `Step ${stage + 1} of ${rows.length}`;
  $("back").disabled = stage === 0;
  $("next").disabled = stage === (path.length || rows.length) - 1;
  const track = $("pipeline");
  const compact = report.stages.length > 3 || report.stages.some((s) => s.expression.length > 34);
  track.classList.toggle("compact", compact);
  track.replaceChildren();
  report.stages.forEach((s, i) => {
    if (i && !compact) track.append(node("span", "→", "arrow"));
    const b = button("", () => go(i), stage === i);
    b.className = "stage";
    b.append(
      node("small", (compact ? "" : "Step ") + String(i + 1).padStart(2, "0")),
      node("code", s.expression),
      node("span", `${s.inputs} in → ${s.outputs} out`),
    );
    const lost = rows[i].filter((r) => r.output === null).length;
    if (lost) {
      b.lastChild.classList.add("loss");
      b.title = lost + " dropped";
    }
    if (compact && path[i]) {
      const ordinal = path[i].output;
      b.append(node("span", ordinal === null ? "Dropped" : "#" + (ordinal + 1), "lineage"));
    }
    track.append(b);
  });
  const active = track.querySelector("[aria-current=true]");
  if (compact) {
    if (
      active.offsetTop < track.scrollTop ||
      active.offsetTop + active.offsetHeight > track.scrollTop + track.clientHeight
    )
      track.scrollTop = active.offsetTop - (track.clientHeight - active.offsetHeight) / 2;
  } else
    track.scrollLeft =
      active.offsetLeft - track.offsetLeft - (track.clientWidth - active.offsetWidth) / 2;
  const dropped = rows[stage].filter((r) => r.output === null).length;
  $("counts").textContent =
    `${current.inputs} in → ${current.outputs} out${dropped ? " · " + dropped + " dropped" : ""}`;
}
function diagnostic() {
  const d = report.diagnostics.find((item) => item.stage === stage);
  const warning = $("warning");
  warning.hidden = !d;
  warning.replaceChildren();
  if (!d) return;
  const text = node("div");
  text.append(node("strong", d.code), d.message);
  warning.append(text);
  if (!d.suggestion) return;
  const [before, old, after] = splitSpan($("filter").value, d.suggestion);
  const replacement = d.suggestion.replacement;
  const fix = button("Apply fix ↗", () => {
    $("filter").value = before + replacement + after;
    run(stage);
  });
  fix.title = `Replace ${old} with ${replacement} and rerun`;
  text.append(node("div", `${old} → ${replacement}`));
  warning.append(fix);
}
function inspector() {
  const trail = $("path");
  const compact = $("pipeline").classList.contains("compact");
  const end = path.at(-1);
  trail.replaceChildren(path.length ? "Record path" : "Select a row or result to trace a record.");
  if (end && compact) {
    trail.replaceChildren(
      end.output === null
        ? `Dropped at step ${path.length}`
        : `Tracing result #${end.output + 1} · # marks each step’s output`,
    );
  }
  if (!compact)
    path.forEach((row, i) => {
      if (i) trail.append("→");
      trail.append(
        button(
          `${i + 1} · ${row.output === null ? "Dropped" : "#" + (row.output + 1)}`,
          () => go(i),
          stage === i,
        ),
      );
    });
  if (end)
    trail.append(
      button("Clear path", () => {
        path = [];
        render();
      }),
    );
  const data = rows[stage],
    selected = path[stage];
  $("rows").replaceChildren();
  if (!data.length) $("rows").append(node("p", "No input reached this step.", "empty"));
  for (const row of data.slice(page * pageSize, (page + 1) * pageSize)) {
    const b = button("", () => choose(stage, row), row === selected);
    b.className = "row";
    const dropped = row.output === null;
    b.append(
      node("span", row.input + 1),
      node("span", recordPreview(source(row))),
      node("span", dropped ? "× Dropped" : recordPreview(result(row)), dropped ? "drop" : "pass"),
    );
    $("rows").append(b);
  }
  $("pages").replaceChildren();
  if (data.length > pageSize) {
    const move = (delta) => {
      page += delta;
      inspector();
    };
    const prev = button("Previous", () => move(-1)),
      next = button("More", () => move(1));
    prev.disabled = !page;
    next.disabled = (page + 1) * pageSize >= data.length;
    $("pages").append(prev, `Page ${page + 1} of ${Math.ceil(data.length / pageSize)}`, next);
  }
  $("detail").replaceChildren();
  if (
    selected &&
    data.indexOf(selected) >= page * pageSize &&
    data.indexOf(selected) < (page + 1) * pageSize
  ) {
    const left = node("pre"),
      right = node("pre");
    paintJSON(left, pretty(source(selected)) ?? "Sample omitted");
    paintJSON(
      right,
      selected.output === null ? "No output" : (pretty(result(selected)) ?? "Sample omitted"),
    );
    const label = (name, index, value) =>
      node(
        "small",
        index === null
          ? "Dropped"
          : `${name} #${index + 1}${Array.isArray(value) ? " · Array[" + value.length + "]" : ""}`,
      );
    $("detail").append(
      label("Input", selected.input, source(selected)),
      label("Output", selected.output, selected.output === null ? undefined : result(selected)),
      left,
      right,
    );
  }
}
function output() {
  const last = rows.length - 1,
    count = report.output.length;
  $("total").textContent = `${count} result${count === 1 ? "" : "s"}`;
  $("copy").disabled = !count;
  $("copy").textContent = "Copy";
  $("results").replaceChildren(count ? "" : "∅ Empty stream");
  report.output.slice(0, 16).forEach((value, i) => {
    const b = button(
      preview(value),
      () =>
        choose(
          last,
          rows[last].find((r) => r.output === i),
        ),
      path[last]?.output === i,
    );
    b.prepend(node("small", "#" + (i + 1)));
    b.title = `Trace result ${i + 1}`;
    $("results").append(b);
  });
  if (count > 16) $("results").append(button(`+${count - 16} more in last step`, () => go(last)));
}
function render() {
  $("message").hidden = true;
  $("trace").hidden = false;
  paintFilter();
  pipeline();
  diagnostic();
  inspector();
  output();
}
function stop() {
  worker?.terminate();
  worker = null;
  clearTimeout(timer);
  $("run").disabled = false;
}
function clear(message) {
  stop();
  report = null;
  path = [];
  $("trace").hidden = true;
  $("message").hidden = false;
  $("message").textContent = message;
  paintFilter();
}
function run(preferred) {
  clear("Running trace…");
  const filter = $("filter").value,
    raw = $("input").value;
  if (new Blob([filter, raw]).size > 1048576) return clear("Use a filter and input under 1 MiB.");
  if (!filter.trim()) return clear("Enter a jq filter.");
  try {
    input = JSON.parse(raw);
  } catch (e) {
    expandInput(true);
    return clear("Invalid JSON · " + e.message);
  }
  $("run").disabled = true;
  const job = new Worker("./worker.mjs", { type: "module" });
  worker = job;
  timer = setTimeout(
    () => clear("Trace stopped after 5 seconds. Try a smaller input or a simpler filter."),
    5000,
  );
  job.onerror = () => {
    if (job === worker) clear("Worker failed. Serve the built app over HTTP and try again.");
  };
  job.onmessage = ({ data }) => {
    if (job !== worker) return;
    stop();
    if (data.error) return clear(data.error);
    report = data;
    rows = data.stages.map(records);
    go(preferred ?? data.diagnostics[0]?.stage ?? 0);
  };
  job.postMessage({ filter, input });
}
function expandInput(expanded) {
  $("jsonEditor").hidden = !expanded;
  $("format").hidden = !expanded;
  $("toggle").textContent = expanded ? "Collapse" : "Show JSON";
  $("toggle").setAttribute("aria-expanded", expanded);
}
const narrow = matchMedia("(max-width: 940px)");
narrow.onchange = () => expandInput(!narrow.matches);
expandInput(!narrow.matches);
$("toggle").onclick = () => expandInput($("jsonEditor").hidden);

function reset() {
  const [filter, data] = examples[$("example").selectedIndex];
  $("filter").value = filter;
  $("input").value = pretty(data);
  paintJSON($("inputPaint"), $("input").value);
  run();
}
for (const id of ["input", "filter"]) {
  const field = $(id),
    paint = $(id + "Paint");
  field.onscroll = () => {
    paint.scrollTop = field.scrollTop;
    paint.scrollLeft = field.scrollLeft;
  };
  field.oninput = () => {
    clear("Source changed. Run trace to refresh the pipeline.");
    if (id === "input") paintJSON(paint, field.value);
  };
}
$("format").onclick = () => {
  try {
    $("input").value = pretty(JSON.parse($("input").value));
    paintJSON($("inputPaint"), $("input").value);
  } catch (e) {
    clear("Invalid JSON · " + e.message);
  }
};
$("copy").onclick = async () => {
  try {
    await navigator.clipboard.writeText(report.output.map((v) => JSON.stringify(v)).join("\n"));
    $("copy").textContent = "Copied";
  } catch {
    $("copy").textContent = "Copy blocked";
  }
};
$("back").onclick = () => go(stage - 1);
$("next").onclick = () => go(stage + 1);
$("run").onclick = () => run();
$("reset").onclick = reset;
$("example").onchange = reset;
document.querySelector("kbd").textContent = navigator.platform.includes("Mac") ? "⌘ ↵" : "Ctrl ↵";
window.addEventListener("resize", fitFilter);
document.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
    e.preventDefault();
    run();
    return;
  }
  if (
    !report ||
    e.ctrlKey ||
    e.altKey ||
    e.metaKey ||
    e.shiftKey ||
    e.target.matches("textarea,select")
  )
    return;
  if (e.key === "ArrowLeft") $("back").click();
  if (e.key === "ArrowRight") $("next").click();
});
reset();
