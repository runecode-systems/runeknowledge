export function editableSource(source: string) {
  const bom = source.startsWith("\uFEFF") ? "\uFEFF" : "";
  const body = source.slice(bom.length);
  const text = body.replaceAll("\r\n", "\n");
  const crlf = text !== body;
  if (text.includes("\r") || (crlf && body.replaceAll("\r\n", "").includes("\n"))) {
    return null;
  }
  return { bom, crlf, text };
}

export function exactSource(format: { bom: string; crlf: boolean }, text: string) {
  for (let i = 0; i < text.length; i++) {
    const unit = text.charCodeAt(i);
    if (unit >= 0xd800 && unit <= 0xdbff) {
      const next = text.charCodeAt(++i);
      if (!(next >= 0xdc00 && next <= 0xdfff)) return null;
    } else if (unit >= 0xdc00 && unit <= 0xdfff) {
      return null;
    }
  }
  return format.bom + (format.crlf ? text.replaceAll("\n", "\r\n") : text);
}
