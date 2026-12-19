import { h } from "vue";
import { splitLiteral } from "./reader";

export default function MarkedText({ text, phrase }: { text: string; phrase?: string }) {
  return splitLiteral(text, phrase).map((part, index) => index % 2 ? h("mark", part) : part);
}
