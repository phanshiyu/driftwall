// Placeholder studio page: shows the drawing, the lint counts and the source, and in review mode
// the accept and reject buttons. The token travels in the URL fragment, which never reaches a server.

const token = new URLSearchParams(location.hash.slice(1)).get("t") ?? "";
const POLL_MS = 1500;
const $ = (id) => document.getElementById(id);

let state = null;
let finished = false;
const view = { x: 0, y: 0, k: 1 };

async function call(path, body) {
  const options = { headers: { "X-Driftwall-Token": token } };
  if (body !== undefined) {
    options.method = "POST";
    options.headers["Content-Type"] = "application/json";
    options.body = JSON.stringify(body);
  }
  const response = await fetch(`/api/${path}`, options);
  const type = response.headers.get("Content-Type") ?? "";
  const data = type.includes("json") ? await response.json() : await response.text();
  return { ok: response.ok, status: response.status, data };
}

function applyView() {
  $("stage").style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.k})`;
}

function fit() {
  const svg = $("stage").querySelector("svg");
  if (!svg) return;
  const box = $("canvas").getBoundingClientRect();
  const width = svg.viewBox.baseVal?.width || svg.clientWidth || 1;
  const height = svg.viewBox.baseVal?.height || svg.clientHeight || 1;
  view.k = Math.min(1, box.width / width, box.height / height);
  view.x = (box.width - width * view.k) / 2;
  view.y = (box.height - height * view.k) / 2;
  applyView();
}

function renderSource(text, parseError) {
  const pre = $("source");
  pre.replaceChildren();
  text.split("\n").forEach((content, index) => {
    const line = document.createElement("span");
    line.className = "line" + (parseError?.line === index + 1 ? " bad" : "");
    const number = document.createElement("span");
    number.className = "no";
    number.textContent = String(index + 1);
    line.append(number, content);
    pre.append(line);
  });
}

function renderReview(review) {
  $("review").hidden = !review;
  if (!review) return;
  const target = review.focus ? ` (${review.focus.node ?? `${review.focus.from} -> ${review.focus.to}`})` : "";
  const note = review.conflict ? " The contract file changed on disk since this review began." : "";
  $("review-message").textContent = `${review.message ?? "An agent proposes a contract change."}${target} ${review.changes.length} changes.${note}`;
}

async function render() {
  const found = state.lint.summary ?? {};
  $("summary").textContent = `${found.errors ?? 0} errors, ${found.warnings ?? 0} warnings`;
  const problem = state.parse_error
    ? `line ${state.parse_error.line}: ${state.parse_error.message}`
    : state.scan_error;
  $("problem").hidden = !problem;
  $("problem").textContent = problem ? `${problem} (showing the last good drawing)` : "";
  $("path").textContent = state.contract_path;
  renderSource(state.source, state.parse_error);
  renderReview(state.review);
  const svg = await call("svg");
  if (svg.ok) {
    const first = $("stage").childElementCount === 0;
    $("stage").innerHTML = svg.data;
    if (first) fit();
  }
}

async function load() {
  const result = await call("state");
  if (!result.ok) return;
  state = result.data;
  await render();
}

async function decide(kind) {
  const note = $("review-note").value;
  const result = await call(`review/${kind}`, { base: state.version, note });
  if (result.ok) {
    finished = true;
    $("review-status").textContent = kind === "accept" ? "Accepted. You can close this tab." : "Rejected. You can close this tab.";
    $("accept").disabled = true;
    $("reject").disabled = true;
  } else {
    $("review-status").textContent = result.data.error ?? "Failed.";
    if (result.data.state) {
      state = result.data.state;
      await render();
    }
  }
}

function enablePanZoom() {
  const canvas = $("canvas");
  canvas.addEventListener("wheel", (event) => {
    event.preventDefault();
    const box = canvas.getBoundingClientRect();
    const px = event.clientX - box.left;
    const py = event.clientY - box.top;
    const next = Math.min(8, Math.max(0.1, view.k * Math.exp(-event.deltaY * 0.0015)));
    view.x = px - ((px - view.x) / view.k) * next;
    view.y = py - ((py - view.y) / view.k) * next;
    view.k = next;
    applyView();
  }, { passive: false });
  canvas.addEventListener("pointerdown", (event) => {
    canvas.setPointerCapture(event.pointerId);
    canvas.classList.add("dragging");
  });
  canvas.addEventListener("pointermove", (event) => {
    if (!canvas.hasPointerCapture(event.pointerId)) return;
    view.x += event.movementX;
    view.y += event.movementY;
    applyView();
  });
  const release = (event) => {
    canvas.releasePointerCapture?.(event.pointerId);
    canvas.classList.remove("dragging");
  };
  canvas.addEventListener("pointerup", release);
  canvas.addEventListener("pointercancel", release);
}

async function poll() {
  if (finished) return;
  try {
    const result = await call("version");
    if (result.ok && result.data.version !== state?.version) await load();
  } catch {
    $("summary").textContent = "the studio has stopped";
    finished = true;
  }
}

$("accept").addEventListener("click", () => decide("accept"));
$("reject").addEventListener("click", () => decide("reject"));
enablePanZoom();
load().then(() => setInterval(poll, POLL_MS));
