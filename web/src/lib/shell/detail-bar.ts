/** Keep the previous state in the band between the two distances below the top bar. */
export function nextShown(bottom: number, edge: number, shown: boolean) {
  return shown ? bottom <= edge + 112 : bottom < edge + 72;
}
