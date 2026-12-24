# RuneKnowledge artwork

The project icon uses the refreshed UI palette: carbon blue `#303941`,
warm paper `#FCFCFA`, and red-pencil accent `#ECA094`. The SVG is the
scalable master and the pixel-color-corrected, transparent 1024px PNG is
the source for raster package icons.

Use the same mark for the desktop application now and future web and
mobile clients. Web favicons and mobile platform-specific masks,
backgrounds and adaptive launcher assets should be derived from these
masters when those clients are implemented, rather than redesigning the
mark.

## Regenerate desktop icons

From the `desktop/` directory, using the existing locked Tauri CLI:

```sh
out=$(mktemp -d)
npm run tauri -- icon ../assets/branding/runeknowledge-icon.png --output "$out"
for file in icon.png icon.icns icon.ico 32x32.png 128x128.png 128x128@2x.png; do
  cp "$out/$file" "src-tauri/icons/$file"
done
```

Keep packaging disabled until the normal desktop release qualification.
The temporary output also contains generated assets for other platforms;
only the desktop files listed above are tracked here.
