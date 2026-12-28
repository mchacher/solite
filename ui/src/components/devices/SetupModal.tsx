// Solite's own (spec 063): the flow after a pairing, in one dialog. Step 1: the equipment the box
// proposes for the device (one per output for a relay with two outputs or more, spec 093, each
// with its name, and its type for a relay, spec 118), and the room to put it in (an existing one, or a new one). Step 2: the
// recipes of the catalogue that fit that room, each added in one click (the box installs the
// recipe first when it does not hold it yet).
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  addDataBinding,
  addOrderBinding,
  createEquipment,
  createRecipeInstance,
  deleteEquipment,
  getEquipmentProposal,
  getRecipeProposals,
  installRecipe,
  type EquipmentProposal,
  type RecipeProposal,
} from "../../api";
import { apiErrorStatus, apiErrorText } from "../../lib/api-error";
import { flattenZonesWithPath } from "../../lib/zone-path";
import { useEquipments } from "../../store/useEquipments";
import { useRecipes } from "../../store/useRecipes";
import { useZones } from "../../store/useZones";
import type { Device, EquipmentType } from "../../types";
import { TYPE_LABELS } from "../equipments/equipment-type-meta";
import { Modal } from "../ui/Modal";

const NEW_ROOM = "__new__";
const INPUT =
  "w-full px-3 py-2 text-small bg-surface border border-border rounded-sm text-text focus:outline-none focus:border-primary";
const PRIMARY =
  "px-3 py-1.5 rounded-sm bg-primary-fill text-white text-small font-medium hover:bg-primary-fill-hover disabled:opacity-50";

export function SetupModal({ device, onClose }: { device: Device; onClose: () => void }) {
  const { t } = useTranslation();
  const tree = useZones((s) => s.tree);
  const zones = flattenZonesWithPath(tree);
  // The proposed equipments: the answer, then its `more` (one per other output of a relay).
  const [proposals, setProposals] = useState<EquipmentProposal[] | null>(null);
  const [none, setNone] = useState(false);
  // The room this dialog made, kept so a retry after a failure reuses it.
  const [made, setMade] = useState<{ id: string; name: string } | null>(null);
  const [names, setNames] = useState<string[]>([device.name]);
  // The type picked for each proposed relay; the proposed one (`switch`) while none is.
  const [types, setTypes] = useState<EquipmentType[]>([]);
  // How many of the proposed equipments were made, so a retry after a failure does not make them twice.
  const [madeCount, setMadeCount] = useState(0);
  const [room, setRoom] = useState("");
  const [roomName, setRoomName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [zoneId, setZoneId] = useState<string | null>(null);
  const [recipes, setRecipes] = useState<RecipeProposal[]>([]);
  const [added, setAdded] = useState<string[]>([]);

  useEffect(() => {
    let live = true;
    getEquipmentProposal(device.id)
      .then((p) => {
        if (!live) return;
        const all = [p, ...(p.more ?? [])];
        setProposals(all);
        setNames(all.map((x) => x.name));
      })
      .catch((err) => {
        if (!live) return;
        if (apiErrorStatus(err) === 404) setNone(true);
        else setError(apiErrorText(err));
      });
    return () => {
      live = false;
    };
  }, [device.id]);

  const typeLabel = (type: EquipmentType) => t(TYPE_LABELS[type] ?? type);

  const roomReady = room === NEW_ROOM ? roomName.trim() !== "" : room !== "";

  // The type and bindings of the proposed equipment `i`, as picked (spec 118).
  const picked = (proposal: EquipmentProposal, i: number) =>
    proposal.otherTypes?.find((o) => o.type === types[i]) ?? proposal;

  const create = async () => {
    if (!proposals || !roomReady) return;
    setBusy(true);
    setError(null);
    let equipmentId: string | null = null;
    try {
      let target = room;
      if (room === NEW_ROOM) {
        const wanted = roomName.trim();
        if (made && made.name === wanted) {
          target = made.id;
        } else {
          target = (await useZones.getState().createZone({ name: wanted })).id;
          setMade({ id: target, name: wanted });
        }
      }
      for (const [i, proposal] of proposals.entries()) {
        if (i < madeCount) continue;
        equipmentId = null;
        const chosen = picked(proposal, i);
        const equipment = await createEquipment({
          name: (names[i] ?? proposal.name).trim(),
          type: chosen.type,
          zoneId: target,
        });
        equipmentId = equipment.id;
        for (const b of chosen.dataBindings) await addDataBinding(equipment.id, b);
        for (const b of chosen.orderBindings) await addOrderBinding(equipment.id, b);
        equipmentId = null;
        setMadeCount(i + 1);
      }
      await useEquipments.getState().fetchEquipments();
      setZoneId(target);
      setRecipes(await getRecipeProposals(target));
    } catch (err) {
      // A refused binding leaves no half-made equipment behind; the ones already made stay.
      if (equipmentId) await deleteEquipment(equipmentId).catch(() => undefined);
      void useEquipments.getState().fetchEquipments();
      setError(apiErrorText(err));
    } finally {
      setBusy(false);
    }
  };

  const add = async (proposed: RecipeProposal) => {
    if (!zoneId) return;
    setBusy(true);
    setError(null);
    try {
      let params = proposed.params;
      if (!proposed.installed) {
        await installRecipe(proposed.repo);
        await useRecipes.getState().fetchRecipes();
        // The room's settings are made once the recipe is held: ask again.
        params =
          (await getRecipeProposals(zoneId)).find((r) => r.recipeId === proposed.recipeId)
            ?.params ?? null;
      }
      if (!params) {
        setError(t("setup.needsSettings"));
        return;
      }
      await createRecipeInstance(proposed.recipeId, params);
      await useRecipes.getState().fetchInstances();
      setAdded((list) => [...list, proposed.recipeId]);
      setRecipes(await getRecipeProposals(zoneId));
    } catch (err) {
      setError(apiErrorText(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal title={t("setup.title", { name: device.name })} onClose={onClose}>
      <div className="px-6 py-4 flex flex-col gap-4 overflow-y-auto">
        {zoneId === null ? (
          none ? (
            <p className="text-small text-text-secondary">{t("setup.nothing")}</p>
          ) : proposals === null ? (
            error ? null : (
              <p className="text-small text-text-secondary">{t("setup.loading")}</p>
            )
          ) : (
            <>
              {proposals.map((proposal, i) => (
                <div key={i} className="flex flex-col gap-2">
                  <p className="text-small text-text-secondary">
                    {t("setup.proposed", {
                      type: typeLabel(proposal.type),
                      count:
                        picked(proposal, i).dataBindings.length +
                        picked(proposal, i).orderBindings.length,
                    })}
                  </p>
                  <label className="flex flex-col gap-1 text-small text-text">
                    {t("setup.name")}
                    <input
                      className={INPUT}
                      value={names[i] ?? ""}
                      onInput={(e) => {
                        const value = e.currentTarget.value;
                        setNames((list) => list.map((n, j) => (j === i ? value : n)));
                      }}
                    />
                  </label>
                  {proposal.otherTypes && (
                    <label className="flex flex-col gap-1 text-small text-text">
                      {t("setup.type")}
                      <select
                        className={INPUT}
                        value={picked(proposal, i).type}
                        onChange={(e) => {
                          const value = e.currentTarget.value as EquipmentType;
                          setTypes((list) => {
                            const next = [...list];
                            next[i] = value;
                            return next;
                          });
                        }}
                      >
                        {[proposal, ...(proposal.otherTypes ?? [])].map((o) => (
                          <option key={o.type} value={o.type}>
                            {typeLabel(o.type)}
                          </option>
                        ))}
                      </select>
                    </label>
                  )}
                </div>
              ))}
              <label className="flex flex-col gap-1 text-small text-text">
                {t("setup.room")}
                <select
                  className={INPUT}
                  value={room}
                  onChange={(e) => setRoom(e.currentTarget.value)}
                >
                  <option value="">{t("setup.pickRoom")}</option>
                  {zones.map((z) => (
                    <option key={z.id} value={z.id}>
                      {z.label}
                    </option>
                  ))}
                  <option value={NEW_ROOM}>{t("setup.newRoom")}</option>
                </select>
              </label>
              {room === NEW_ROOM && (
                <input
                  className={INPUT}
                  aria-label={t("setup.newRoomName")}
                  placeholder={t("setup.newRoomName")}
                  value={roomName}
                  onInput={(e) => setRoomName(e.currentTarget.value)}
                />
              )}
              <div className="flex justify-end">
                <button
                  type="button"
                  className={PRIMARY}
                  disabled={busy || !roomReady || names.some((n) => n.trim() === "")}
                  onClick={() => void create()}
                >
                  {t("setup.create")}
                </button>
              </div>
            </>
          )
        ) : (
          <>
            <p className="text-small text-text-secondary">{t("setup.created")}</p>
            {recipes.length === 0 && added.length === 0 && (
              <p className="text-small text-text-secondary">{t("setup.noRecipe")}</p>
            )}
            {added.length > 0 && (
              <p className="text-small text-success">{t("setup.added", { count: added.length })}</p>
            )}
            {recipes.map((r) => (
              <div
                key={r.recipeId}
                className="flex items-start justify-between gap-3 border border-border-light rounded-sm p-3"
              >
                <div>
                  <p className="text-small font-medium text-text">{r.name}</p>
                  <p className="text-small text-text-secondary">{r.description}</p>
                  {!r.installed && (
                    <p className="text-small text-text-tertiary">{t("setup.willInstall")}</p>
                  )}
                </div>
                <button
                  type="button"
                  className={PRIMARY}
                  disabled={busy}
                  onClick={() => void add(r)}
                >
                  {t("setup.add")}
                </button>
              </div>
            ))}
            <div className="flex justify-end">
              <button type="button" className={PRIMARY} onClick={onClose}>
                {t("setup.done")}
              </button>
            </div>
          </>
        )}
        {error && <p className="text-small text-error">{error}</p>}
      </div>
    </Modal>
  );
}
