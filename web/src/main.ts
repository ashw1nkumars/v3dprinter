import '@fontsource-variable/geist-mono';
import '@fontsource-variable/geist';
import './tokens.css';
import './app.css';
import { Engine } from './client';
import { examples } from './examples';
import { formatMs, formatStats } from './format';
import { buildSegments } from './marks';
import type { Diagnostic, ExportFormat, MeshStats } from './protocol';
import { LAYER_MM, layerCount, layerIndex, playHeight, playRate, snapToLayer } from './slicer';
import { Viewer } from './viewer';

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const source = $<HTMLTextAreaElement>('source');
const gutter = $('gutter');
const marks = $('marks');
const issues = $('issues');
const status = $('status');
const overlay = $('overlay');
const statsEl = $('stats');
const layer = $<HTMLInputElement>('layer');
const readout = $('layer-readout');
const playBtn = $<HTMLButtonElement>('play');
const select = $<HTMLSelectElement>('examples');
const downloads = [...document.querySelectorAll<HTMLButtonElement>('.downloads .btn')];

const engine = new Engine();
const viewer = new Viewer($('viewport'));
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

let diagnostics: Diagnostic[] = [];
let stats: MeshStats | null = null;
let height = 0;
let cut = 0;
let playing = false;
let buildTimer = 0;
let busyTimer = 0;
let sectionToken = 0;

function escapeHtml(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function renderEditorDecor(): void {
  const text = source.value;
  const lines = text.split('\n').length;
  const bad = new Set(diagnostics.map((d) => d.line));
  gutter.innerHTML = Array.from({ length: lines }, (_, i) => (bad.has(i + 1) ? `<span class="err">${i + 1}</span>` : `${i + 1}`)).join('\n');
  marks.innerHTML = buildSegments(text, diagnostics)
    .map((s) => (s.error ? `<mark>${escapeHtml(s.text)}</mark>` : escapeHtml(s.text)))
    .join('');
  syncScroll();
}

function syncScroll(): void {
  gutter.scrollTop = source.scrollTop;
  marks.style.transform = `translate(${-source.scrollLeft}px, ${-source.scrollTop}px)`;
}

function renderIssues(): void {
  issues.replaceChildren(
    ...diagnostics.map((d) => {
      const li = document.createElement('li');
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'issue';
      const where = document.createElement('span');
      where.className = 'where';
      where.textContent = `${d.line}:${d.column}`;
      b.append(where, d.message);
      if (d.hint) {
        const h = document.createElement('span');
        h.className = 'hint';
        h.textContent = d.hint;
        b.append(h);
      }
      b.addEventListener('click', () => jumpTo(d));
      li.append(b);
      return li;
    }),
  );
}

function jumpTo(d: Diagnostic): void {
  const lines = source.value.split('\n');
  const offset = lines.slice(0, d.line - 1).reduce((n, l) => n + l.length + 1, 0) + d.column - 1;
  source.focus();
  source.setSelectionRange(offset, offset + 1);
}

function setStatus(text: string, state: '' | 'ok' | 'error' | 'busy' = ''): void {
  status.dataset.state = state;
  status.replaceChildren();
  if (state === 'busy') {
    const s = document.createElement('span');
    s.className = 'spinner';
    status.append(s);
  }
  status.append(text);
}

function setOverlay(text: string | null, kind = ''): void {
  overlay.hidden = text === null;
  overlay.textContent = text ?? '';
  overlay.dataset.kind = kind;
}

function renderStats(): void {
  const items = stats ? formatStats(stats) : ['size', 'volume', 'mass', 'triangles', 'watertight'].map((label) => ({ label, value: '-', unit: '' }));
  statsEl.replaceChildren(
    ...items.map((i) => {
      const wrap = document.createElement('div');
      wrap.className = 'stat';
      wrap.dataset.bad = String(i.label === 'watertight' && i.value === 'no');
      const dt = document.createElement('dt');
      dt.textContent = i.label;
      const dd = document.createElement('dd');
      dd.textContent = i.value;
      if (i.unit) {
        const u = document.createElement('span');
        u.className = 'unit';
        u.textContent = i.unit;
        dd.append(u);
      }
      wrap.append(dt, dd);
      return wrap;
    }),
  );
}

function renderReadout(): void {
  if (!stats) {
    readout.textContent = 'z -';
    return;
  }
  readout.innerHTML = `z <b>${cut.toFixed(2)}</b> mm &nbsp; layer <b>${layerIndex(cut, height)}</b> / ${layerCount(height)}`;
}

function enableControls(): void {
  const ok = stats !== null && diagnostics.length === 0;
  for (const b of downloads) b.disabled = !ok;
  layer.disabled = stats === null;
  playBtn.disabled = stats === null || reducedMotion;
  playBtn.title = reducedMotion ? 'Playback is off because reduced motion is on. Use the slider.' : '';
}

async function build(): Promise<void> {
  clearTimeout(busyTimer);
  busyTimer = window.setTimeout(() => setStatus('meshing', 'busy'), 100);
  const text = source.value;
  if (text.trim() === '') {
    clearTimeout(busyTimer);
    diagnostics = [];
    stats = null;
    renderEditorDecor();
    renderIssues();
    renderStats();
    renderReadout();
    viewer.clear();
    stopPlay();
    setOverlay('Describe a part on the left');
    setStatus('empty');
    enableControls();
    return;
  }
  const res = await engine.build(text);
  if (!res) return;
  clearTimeout(busyTimer);
  diagnostics = res.diagnostics;
  renderEditorDecor();
  renderIssues();

  if (res.diagnostics.length > 0) {
    setStatus(`${res.diagnostics.length} ${res.diagnostics.length === 1 ? 'problem' : 'problems'}`, 'error');
    setOverlay(stats ? 'showing the last valid part' : 'fix the problems to see the part', stats ? 'stale' : '');
  } else if (res.message || !res.stats || !res.positions || !res.indices) {
    setStatus(res.message ?? 'meshing failed', 'error');
    setOverlay(res.message ?? 'meshing failed');
  } else {
    const first = stats === null;
    stats = res.stats;
    height = stats.max[2];
    viewer.setMesh(res.positions, res.indices, stats.min, stats.max, first);
    layer.max = String(height);
    layer.min = String(Math.min(LAYER_MM, height));
    stopPlay();
    setCut(height);
    setOverlay(null);
    setStatus(`meshed in ${formatMs(res.ms)}${stats.watertight ? '' : ', not watertight'}`, stats.watertight ? 'ok' : 'error');
    renderStats();
  }
  enableControls();
}

function scheduleBuild(delay: number): void {
  window.clearTimeout(buildTimer);
  buildTimer = window.setTimeout(() => void build(), delay);
}

/** Move the cut to z (snapped to a layer) and refresh the cut-face outline. */
function setCut(z: number): void {
  cut = z >= height - 1e-6 ? height : snapToLayer(z, height);
  layer.value = String(cut);
  renderReadout();
  viewer.setCut(cut, height);
  const sliceZ = Math.min(cut, height - LAYER_MM / 2);
  const token = ++sectionToken;
  void engine.section(sliceZ).then((s) => {
    if (s && token === sectionToken) viewer.setSlice(s.z, s.loops);
  });
}

let playFrame = 0;
let playStart = 0;

function stopPlay(): void {
  playing = false;
  cancelAnimationFrame(playFrame);
  playBtn.setAttribute('aria-pressed', 'false');
  $('play-icon').hidden = false;
  $('pause-icon').hidden = true;
}

function startPlay(): void {
  playing = true;
  playBtn.setAttribute('aria-pressed', 'true');
  $('play-icon').hidden = true;
  $('pause-icon').hidden = false;
  const rate = playRate(height);
  const fromLayers = cut >= height - 1e-6 ? 0 : layerIndex(cut, height) - 1;
  playStart = performance.now() - (fromLayers / rate) * 1000;
  const tick = (now: number) => {
    if (!playing) return;
    const z = playHeight(now - playStart, rate, height);
    if (z !== cut) setCut(z);
    if (z >= height - 1e-6) stopPlay();
    else playFrame = requestAnimationFrame(tick);
  };
  playFrame = requestAnimationFrame(tick);
}

source.addEventListener('input', () => {
  renderEditorDecor();
  scheduleBuild(350);
});
source.addEventListener('scroll', syncScroll);
layer.addEventListener('input', () => {
  stopPlay();
  setCut(Number(layer.value));
});
playBtn.addEventListener('click', () => (playing ? stopPlay() : startPlay()));
$('fit').addEventListener('click', () => viewer.fit());
document.addEventListener('visibilitychange', () => {
  if (document.hidden) stopPlay();
});

for (const ex of examples) select.append(new Option(ex.title, ex.id));
select.addEventListener('change', () => {
  const ex = examples.find((e) => e.id === select.value);
  if (!ex) return;
  source.value = ex.source;
  stats = null;
  renderEditorDecor();
  scheduleBuild(0);
});

for (const b of downloads) {
  b.addEventListener('click', async () => {
    const format = b.dataset.format as ExportFormat;
    b.disabled = true;
    try {
      setStatus(`exporting ${format}`, 'busy');
      const bytes = await engine.export(format);
      setStatus(`exported ${format}`, 'ok');
      const url = URL.createObjectURL(new Blob([bytes as BlobPart]));
      const a = document.createElement('a');
      a.href = url;
      a.download = `${select.value || 'part'}.${format}`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      setStatus(String(e), 'error');
    } finally {
      enableControls();
    }
  });
}

renderStats();
setOverlay('Describe a part on the left');
const first = examples.find((e) => e.id === 'mounting-plate') ?? examples[0];
if (first) {
  select.value = first.id;
  source.value = first.source;
}
renderEditorDecor();
setStatus('loading the engine', 'busy');
scheduleBuild(0);
