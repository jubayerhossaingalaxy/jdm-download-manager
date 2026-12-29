# Toolbar Icon SVG Set

A matching Light + Dark SVG icon pack for the toolbar shown in the reference screenshots.

## Included

- **11 icon designs** in two themes (**22 standalone SVG files**).
- Identical 48×48 viewBox and path geometry in both themes. Only stroke/fill colors change.
- Transparent backgrounds; no text or toolbar background is baked into the icons.
- `preview.html` to compare both themes side by side.
- `docs/preview.png` visual preview of both themes.
- `manifest.json` with filenames and labels.

## Icons

| File | Toolbar action |
|---|---|
| `add-url.svg` | Add URL |
| `resume.svg` | Resume |
| `stop.svg` | Stop |
| `stop-all.svg` | Stop All |
| `delete.svg` | Delete |
| `delete-completed.svg` | Delete Completed |
| `options.svg` | Options |
| `scheduler.svg` | Scheduler |
| `start-queue.svg` | Start Queue |
| `stop-queue.svg` | Stop Queue |
| `tell-a-friend.svg` | Tell a Friend |

## Use

Choose the theme folder and reference the desired icon:

```html
<img src="light/add-url.svg" width="32" height="32" alt="Add URL">
```

For dark mode, use the matching file under `dark/`:

```html
<img src="dark/add-url.svg" width="32" height="32" alt="Add URL">
```

Recommended display sizes: **24, 28, 32, or 40 px**. Keep width and height equal to preserve the icon proportions. Use a transparent toolbar button background and let the application theme control the surrounding surface and label color.

## Theme rule

Do not swap icon designs between themes. Switch only the asset folder (`light/` ↔ `dark/`). Each corresponding pair has matching shapes and geometry.
