/** Read the area an SVG draws in, so it can be scaled without distorting. */
export function readViewBox(svg: string) {
  const root = svg.match(/<svg[^>]*>/)?.[0] ?? '';
  const read = (name: string) => root.match(new RegExp(`\\s${name}="([^"]+)"`))?.[1];
  const viewBox = read('viewBox');
  if (viewBox) return viewBox;
  const [width, height] = [Number(read('width')), Number(read('height'))];
  if (!(width > 0 && height > 0)) throw new Error('The logo needs a view box, or a width and height in pixels');
  return `0 0 ${width} ${height}`;
}
