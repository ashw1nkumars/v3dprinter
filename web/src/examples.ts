const files = import.meta.glob('../../examples/*.v3d', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;

export interface Example {
  id: string;
  title: string;
  source: string;
}

export const examples: Example[] = Object.entries(files)
  .map(([path, source]) => {
    const id = path.split('/').pop()!.replace(/\.v3d$/, '');
    return { id, title: id.replace(/-/g, ' '), source };
  })
  .sort((a, b) => a.id.localeCompare(b.id));
