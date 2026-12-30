// Zoo's painted-toy icons: the files of assets/icons/zoo-hud, staged by scripts/stage-asset-releases.ts.
// An icon repeats the words beside it, so it has no text of its own.

/** An icon by its id in the kit, such as `tool.path` or `species.zebra`. */
export function HudIcon({ id, size = 32 }: { id: string; size?: number }) {
  return (
    <img
      className="hud-icon"
      src={new URL(`zoo-hud/${id}.svg`, document.baseURI).href}
      width={size}
      height={size}
      alt=""
      draggable={false}
    />
  )
}
