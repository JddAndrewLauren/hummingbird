// Supplies on the page (#954): one supply's name, step and drying, changed
// in place (`SupplyControls`, the same on the front page's list and on every
// need that names it), and that list (`SuppliesList`): each supply still
// being waited for, with links to what is waiting on it. What a step means
// is `supplies.ts`'s. Each write names the `supplies.yaml` revision its edit
// began on, so one over an outside change is refused.
import { Droplets, Package } from "lucide-react";
import { useContext } from "react";
import { Editable } from "./Editable";
import type { Supply } from "./library";
import { isMet, stepOf, SuppliesContext, supplyName, type Place } from "./supplies";

const nothing = () => {};

export function SupplyControls({ supply: s, readOnly = false }: { supply: Supply; readOnly?: boolean }) {
  const supplies = useContext(SuppliesContext);
  const change = readOnly ? undefined : supplies?.change;
  const base = supplies?.file.revision ?? "";
  const name = supplyName(s);
  const arrived = s.state === "arrived";
  const step = <span className={`pill sup-${isMet(s) ? "met" : s.state}`}>{stepOf(s)}</span>;
  if (!change) {
    return (
      <span className="supply" data-supply={s.id}>
        <span className="need-text">{name}</span>
        {step}
      </span>
    );
  }
  return (
    <span className="supply" data-supply={s.id}>
      <Editable label="Supply" className="need-text" value={s.name} placeholder="Name this supply" base={base} onSave={(text, from) => change(s.id, { name: text }, from ?? base)} />
      {step}
      <span className="supply-steps" role="group" aria-label={`Steps of ${name}`}>
        <label title={arrived ? "Untick to set it back to ordered" : "Tick when it has arrived"}>
          <input type="checkbox" checked={arrived} onChange={(e) => change(s.id, { state: e.target.checked ? "arrived" : "ordered" }, base).catch(nothing)} />
          Arrived
        </label>
        {s.needs_drying && (
          <label className={arrived ? undefined : "off"} title={arrived ? "Tick when it is dried" : "Once it has arrived"}>
            <input type="checkbox" checked={s.dried} disabled={!arrived} onChange={(e) => change(s.id, { dried: e.target.checked }, base).catch(nothing)} />
            Dried
          </label>
        )}
        <button type="button" className={`chip sm${s.needs_drying ? " on" : ""}`} aria-pressed={s.needs_drying} title={s.needs_drying ? "It needs drying. Click if it does not" : "Click if it needs drying"} onClick={() => change(s.id, { needs_drying: !s.needs_drying }, base).catch(nothing)}>
          <Droplets size={13} aria-hidden />
          Needs drying
        </button>
      </span>
    </span>
  );
}

export function SuppliesList({ placeHref, onPlace }: { placeHref: (p: Place) => string; onPlace: (p: Place) => void }) {
  const supplies = useContext(SuppliesContext);
  if (!supplies || (supplies.waiting.length === 0 && !supplies.file.error)) return null;
  return (
    <section className="card supplies" aria-labelledby="supplies-title" data-supplies>
      <header>
        <h2 id="supplies-title">Supplies</h2>
        {supplies.waiting.length > 0 && <span className="hb-meta">{supplies.waiting.length} waited for</span>}
      </header>
      {supplies.file.error && (
        <p className="notice" role="status">
          {supplies.file.error}. Nothing is written to it until it is fixed by hand.
        </p>
      )}
      <ul>
        {supplies.waiting.map(({ supply, places }) => (
          <li key={supply.id}>
            <Package size={16} aria-hidden />
            <div>
              <SupplyControls supply={supply} />
              <span className="supply-places">
                <span className="hb-meta">Holds up</span>
                {places.map((p, i) => (
                  <a
                    key={i}
                    href={placeHref(p)}
                    onClick={(e) => {
                      if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
                      e.preventDefault();
                      onPlace(p);
                    }}
                  >
                    {p.label}
                    {p.archived && " (archived)"}
                  </a>
                ))}
              </span>
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}
