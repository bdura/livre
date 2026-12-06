// DOM-free: the document the address names, a link or a sample, tested under Node.

/** A document the address can name: a link to fetch, or one of the page's samples by file name. */
export type Source = { link: string } | { sample: string };

/**
 * The document `params` name: `url` before `sample`, or null when they name none. A sample
 * comes back as named: the caller checks that the page offers it.
 */
export function readSource(params: URLSearchParams): Source | null {
  const link = params.get("url");
  if (link) return { link };
  const sample = params.get("sample");
  return sample ? { sample } : null;
}

/** Name `source` in `params`, as `url` or `sample` but never both; null deletes both. */
export function writeSource(params: URLSearchParams, source: Source | null): void {
  params.delete("url");
  params.delete("sample");
  if (source === null) return;
  if ("link" in source) params.set("url", source.link);
  else params.set("sample", source.sample);
}
