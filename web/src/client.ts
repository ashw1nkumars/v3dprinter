import type { ExportFormat, Request, Response } from './protocol';

type NewRequest = Request extends infer R ? (R extends unknown ? Omit<R, 'id'> : never) : never;
/** Cells along the longest side of the preview mesh. Exports use the finer default. */
export const PREVIEW_CELLS = 112;

type Built = Extract<Response, { kind: 'built' }>;
type Section = Extract<Response, { kind: 'section' }>;

interface Pending<T> {
  resolve: (v: T | null) => void;
  reject: (e: Error) => void;
}

/**
 * Talks to the worker. Builds and sections are coalesced: while one is running only the
 * newest request waits, and the ones it replaces resolve with null ("superseded").
 */
export class Engine {
  private worker: Worker;
  private next = 1;
  private calls = new Map<number, Pending<Response>>();
  private busy: { build: boolean; section: boolean } = { build: false, section: false };
  private waiting: { build: (() => void) | null; section: (() => void) | null } = { build: null, section: null };
  private supersede: { build: (() => void) | null; section: (() => void) | null } = { build: null, section: null };
  onBusy: (busy: boolean) => void = () => undefined;

  constructor() {
    this.worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
    this.worker.onmessage = (e: MessageEvent<Response>) => {
      const call = this.calls.get(e.data.id);
      if (!call) return;
      this.calls.delete(e.data.id);
      if (e.data.kind === 'failed') call.reject(new Error(e.data.message));
      else call.resolve(e.data);
    };
    this.worker.onerror = (e) => {
      for (const call of this.calls.values()) call.reject(new Error(e.message));
      this.calls.clear();
    };
  }

  private send<T extends Response>(req: NewRequest, transfer: Transferable[] = []): Promise<T | null> {
    const id = this.next++;
    return new Promise((resolve, reject) => {
      this.calls.set(id, { resolve: resolve as (v: Response | null) => void, reject });
      this.worker.postMessage({ ...req, id }, transfer);
    });
  }

  private coalesced<T extends Response>(lane: 'build' | 'section', req: NewRequest): Promise<T | null> {
    return new Promise((resolve, reject) => {
      const run = () => {
        this.busy[lane] = true;
        this.onBusy(this.busy.build);
        this.send<T>(req)
          .then(resolve, reject)
          .finally(() => {
            this.busy[lane] = false;
            this.onBusy(this.busy.build);
            const next = this.waiting[lane];
            this.waiting[lane] = null;
            this.supersede[lane] = null;
            next?.();
          });
      };
      if (!this.busy[lane]) return run();
      this.supersede[lane]?.();
      this.supersede[lane] = () => resolve(null);
      this.waiting[lane] = run;
    });
  }

  build(source: string, cells = PREVIEW_CELLS): Promise<Built | null> {
    return this.coalesced<Built>('build', { kind: 'build', source, cells });
  }

  section(z: number): Promise<Section | null> {
    return this.coalesced<Section>('section', { kind: 'section', z });
  }

  async export(format: ExportFormat): Promise<Uint8Array> {
    const res = await this.send<Extract<Response, { kind: 'exported' }>>({ kind: 'export', format });
    if (!res) throw new Error('export was cancelled');
    return res.bytes;
  }
}
