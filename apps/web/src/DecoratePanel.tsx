// Decorate (#100, 100a): the compact interim controls for placing decorative scenery, editing a
// multi-selection and exporting, importing and placing blueprints. #222 may restyle or move them;
// every rule, price, limit and diagnostic comes from zoo-core, this panel only gathers choices.
import { useState } from "react"

import type { BlueprintSummary, Snapshot } from "./game-types"
import { HudIcon } from "./HudIcon"
import { money } from "./ManagementWorkspace"

export type DecorateMode = "place" | "select" | "blueprint"

export type DecorateState = {
  mode: DecorateMode
  /** The catalog key placed by a tap in Place mode. */
  piece: string
  /** Cosmetic offset from the tile centre in quarter tiles, and rotation in 45° steps. */
  offsetX: number
  offsetY: number
  rotation: number
  /** Decoration IDs picked in Select mode. */
  selection: number[]
  /** The last rectangle dragged in Select mode: the blueprint capture area. */
  area: { a: { x: number; y: number }; b: { x: number; y: number } } | null
  /** The blueprint document placed by a tap in Blueprint mode, as zoo-core will read it. */
  blueprint: string | null
  /** zoo-core's validation of `blueprint`. */
  summary: BlueprintSummary | null
  /** Quarter turns clockwise applied when placing the blueprint. */
  quarters: number
}

/** The starting controls; an empty `piece` means the catalog's first piece. */
export const INITIAL_DECORATE_STATE: DecorateState = {
  mode: "place",
  piece: "",
  offsetX: 0,
  offsetY: 0,
  rotation: 0,
  selection: [],
  area: null,
  blueprint: null,
  summary: null,
  quarters: 0,
}

const MODES: { mode: DecorateMode; label: string }[] = [
  { mode: "place", label: "Place" },
  { mode: "select", label: "Select" },
  { mode: "blueprint", label: "Blueprint" },
]

const PLAZA_THEME = "visitor_plaza"
const THEME_LABELS: Record<string, string> = {
  natural_savanna: "Nature",
  [PLAZA_THEME]: "Visitor plaza",
}

export function DecoratePanel({
  snapshot,
  state,
  onChange,
  onDuplicate,
  onDelete,
  onCapture,
  onImport,
  onFurnishing,
}: {
  snapshot: Snapshot
  state: DecorateState
  onChange: (update: Partial<DecorateState>) => void
  onDuplicate: (direction: "east" | "south") => void
  onDelete: () => void
  onCapture: () => void
  onImport: (document: string) => void
  /** Switches to the build tool of a facility guests use. */
  onFurnishing: (key: string) => void
}) {
  const catalog = snapshot.decoration_catalog
  const [draft, setDraft] = useState("")
  const themes = [...new Set(catalog.pieces.map((piece) => piece.theme))]
  const theme = catalog.pieces.find((piece) => piece.key === state.piece)?.theme
  const pieces = catalog.pieces.filter((piece) => piece.theme === theme)
  // Benches, bins and signs are facilities with a function (#101, #116): the plaza offers them
  // beside its decorations, and zoo-core's facility rules place them.
  const furnishings = snapshot.facility_catalog.filter((offer) =>
    catalog.blueprint.furnishings.includes(offer.key),
  )
  const limit = catalog.max_offset_quarters
  const nudge = (axis: "offsetX" | "offsetY", by: number) =>
    onChange({ [axis]: Math.max(-limit, Math.min(limit, state[axis] + by)) })
  const exportBlueprint = () => {
    if (!state.blueprint) {
      return
    }
    const url = URL.createObjectURL(new Blob([state.blueprint], { type: "application/json" }))
    const link = document.createElement("a")
    link.href = url
    link.download = "zoo-blueprint.json"
    link.click()
    URL.revokeObjectURL(url)
  }
  return (
    <div className="decorate-panel" role="group" aria-label="Decorate">
      <div className="decorate-modes">
        {MODES.map(({ mode, label }) => (
          <button
            key={mode}
            data-decorate-mode={mode}
            className={state.mode === mode ? "active" : ""}
            aria-pressed={state.mode === mode}
            onClick={() => onChange({ mode })}
          >
            {label}
          </button>
        ))}
      </div>
      {state.mode === "place" && (
        <>
          {themes.length > 1 && (
            <div className="decorate-themes" role="group" aria-label="Theme">
              {themes.map((key) => (
                <button
                  key={key}
                  data-decorate-theme={key}
                  className={key === theme ? "active" : ""}
                  aria-pressed={key === theme}
                  onClick={() => {
                    const first = catalog.pieces.find((piece) => piece.theme === key)
                    if (first) {
                      onChange({ piece: first.key })
                    }
                  }}
                >
                  {THEME_LABELS[key] ?? key}
                </button>
              ))}
            </div>
          )}
          <div className="decorate-pieces" role="group" aria-label="Decorations, looks only">
            {pieces.map((piece) => (
              <button
                key={piece.key}
                data-decoration={piece.key}
                className={state.piece === piece.key ? "active" : ""}
                aria-pressed={state.piece === piece.key}
                onClick={() => onChange({ piece: piece.key })}
              >
                <HudIcon id={`decoration.${piece.key}`} size={28} />
                {piece.label} · {money(piece.build_cents)}
              </button>
            ))}
          </div>
          {theme === PLAZA_THEME && furnishings.length > 0 && (
            <div className="decorate-furnishings" role="group" aria-label="Used by guests">
              <span>Used by guests:</span>
              {furnishings.map((offer) => (
                <button
                  key={offer.key}
                  data-furnishing={offer.key}
                  onClick={() => onFurnishing(offer.key)}
                >
                  {offer.label} · {money(offer.build_cost_cents)}
                </button>
              ))}
            </div>
          )}
          <div className="decorate-transform">
            <button
              aria-label="Rotate left 45°"
              onClick={() =>
                onChange({
                  rotation: (state.rotation + catalog.rotation_steps - 1) % catalog.rotation_steps,
                })
              }
            >
              ⟲
            </button>
            <span data-decorate-rotation={state.rotation}>
              {(state.rotation * 360) / catalog.rotation_steps}°
            </span>
            <button
              aria-label="Rotate right 45°"
              onClick={() => onChange({ rotation: (state.rotation + 1) % catalog.rotation_steps })}
            >
              ⟳
            </button>
            <button aria-label="Nudge west" onClick={() => nudge("offsetX", -1)}>
              ←
            </button>
            <button aria-label="Nudge north" onClick={() => nudge("offsetY", -1)}>
              ↑
            </button>
            <button aria-label="Nudge south" onClick={() => nudge("offsetY", 1)}>
              ↓
            </button>
            <button aria-label="Nudge east" onClick={() => nudge("offsetX", 1)}>
              →
            </button>
            <button
              aria-label="Snap to tile centre"
              onClick={() => onChange({ offsetX: 0, offsetY: 0, rotation: 0 })}
            >
              Snap
            </button>
          </div>
        </>
      )}
      {state.mode === "select" && (
        <div className="decorate-selection">
          <span data-decorate-selected={state.selection.length}>
            {state.selection.length} selected
          </span>
          <button
            disabled={state.selection.length === 0}
            onClick={() => onDuplicate("east")}
            aria-label="Duplicate east"
          >
            ⧉ →
          </button>
          <button
            disabled={state.selection.length === 0}
            onClick={() => onDuplicate("south")}
            aria-label="Duplicate south"
          >
            ⧉ ↓
          </button>
          <button disabled={state.selection.length === 0} onClick={onDelete}>
            Delete
          </button>
          <button
            disabled={state.selection.length === 0 && !state.area}
            onClick={() => onChange({ selection: [], area: null })}
          >
            Clear
          </button>
          <button disabled={!state.area} onClick={onCapture}>
            Save as blueprint
          </button>
        </div>
      )}
      {state.mode === "blueprint" && (
        <div className="decorate-blueprint">
          <span className={state.summary?.ok === false ? "invalid" : ""} role="status">
            {state.summary?.message ?? "Capture an area in Select mode, or import a blueprint."}
          </span>
          <button
            disabled={!state.summary?.ok}
            aria-label="Rotate blueprint 90°"
            onClick={() => onChange({ quarters: (state.quarters + 1) % 4 })}
          >
            ⟳ {state.quarters * 90}°
          </button>
          <button disabled={!state.summary?.ok} onClick={exportBlueprint}>
            Export
          </button>
          <details>
            <summary>Import</summary>
            <textarea
              aria-label="Blueprint JSON"
              rows={3}
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
            />
            <button disabled={draft.trim() === ""} onClick={() => onImport(draft)}>
              Load
            </button>
            <input
              type="file"
              accept="application/json,.json"
              aria-label="Blueprint file"
              onChange={async (event) => {
                const file = event.target.files?.[0]
                if (file) {
                  onImport(await file.text())
                }
              }}
            />
          </details>
        </div>
      )}
    </div>
  )
}
