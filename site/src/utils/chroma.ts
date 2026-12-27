/** What 4:2:0 does to a picture: brightness for each pixel, one color for each 2 × 2 block. */
export function halveChroma({ data, width, height }: ImageData) {
  const blocksPerRow = Math.ceil(width / 2);
  const blockCount = blocksPerRow * Math.ceil(height / 2);
  const blue = new Float32Array(blockCount);
  const red = new Float32Array(blockCount);
  const pixels = new Uint8Array(blockCount);

  function blockOf(pixel: number) {
    const x = pixel % width;
    const y = Math.floor(pixel / width);
    return (y >> 1) * blocksPerRow + (x >> 1);
  }

  function lumaOf(offset: number) {
    return 0.2126 * data[offset] + 0.7152 * data[offset + 1] + 0.0722 * data[offset + 2];
  }

  for (let pixel = 0; pixel < width * height; pixel++) {
    const offset = pixel * 4;
    const block = blockOf(pixel);
    blue[block] += (data[offset + 2] - lumaOf(offset)) / 1.8556;
    red[block] += (data[offset] - lumaOf(offset)) / 1.5748;
    pixels[block] += 1;
  }

  const result = new Uint8ClampedArray(data.length);
  for (let pixel = 0; pixel < width * height; pixel++) {
    const offset = pixel * 4;
    const block = blockOf(pixel);
    const luma = lumaOf(offset);
    const cb = blue[block] / pixels[block];
    const cr = red[block] / pixels[block];
    result[offset] = luma + 1.5748 * cr;
    result[offset + 1] = luma - 0.1873 * cb - 0.4681 * cr;
    result[offset + 2] = luma + 1.8556 * cb;
    result[offset + 3] = 255;
  }
  return result;
}
