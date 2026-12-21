/** Downloads original files individually or as a ZIP (docs/streaming.md, "Downloads"). */
export function download(kind: 'track' | 'album' | 'audiobook', id: number): void {
  const link = document.createElement('a');
  link.href = `/api/${kind}s/${id}/download`;
  link.download = '';
  link.click();
}
