// Settings: the upload limit, downloads at once, and whether links and .torrent files open mmagnet. Done saves what
// was changed, Escape saves nothing.

import { useCallback, useEffect, useState } from "react";
import { problemText, readSettings, type Settings, saveSettings } from "../api.ts";
import { Button } from "../design/button.tsx";
import { Dialog } from "../design/dialog.tsx";
import { Notice } from "../design/notice.tsx";
import { Stepper } from "../design/stepper.tsx";
import { Switch } from "../design/switch.tsx";
import { readNumber, stepActive, stepUpload, uploadText } from "../settings-values.ts";

export function SettingsDialog({ onClose }: { onClose: () => void }) {
  const [settings, setSettings] = useState<Settings>();
  const [upload, setUpload] = useState("");
  const [active, setActive] = useState("");
  const [links, setLinks] = useState(false);
  const [busy, setBusy] = useState(false);
  const [sentences, setSentences] = useState<string[]>([]);
  const [error, setError] = useState<string>();

  // `told` is what a Save had to say; it stays above the notes of the links.
  const load = useCallback(async (told: string[]) => {
    const read = await readSettings();
    setSettings(read);
    setUpload(uploadText(read.uploadLimitKbps));
    setActive(String(read.maxActive));
    setLinks(read.links ?? false);
    setSentences([...new Set([...told, ...read.notes])]);
  }, []);

  useEffect(() => {
    load([]).catch((reason) => setError(problemText(reason)));
  }, [load]);

  const least = settings?.minUploadLimitKbps ?? 1;
  const limit = readNumber(upload, least);
  const count = readNumber(active, 1);
  const invalid = [
    settings && limit === undefined && `The upload limit is a number from ${least} KB/s.`,
    settings && count === undefined && "Downloads at once is a number from 1.",
  ].filter((problem) => typeof problem === "string");

  const done = async () => {
    if (!settings) return onClose();
    const change = {
      uploadLimitKbps: limit === settings.uploadLimitKbps ? null : (limit ?? null),
      maxActive: count === settings.maxActive ? null : (count ?? null),
      links: links === (settings.links ?? false) ? null : links,
    };
    if (Object.values(change).every((value) => value === null)) return onClose();
    setBusy(true);
    setError(undefined);
    try {
      const told = await saveSettings(change);
      if (told.length === 0) return onClose();
      await load(told);
    } catch (reason) {
      setError(problemText(reason));
    }
    setBusy(false);
  };

  return (
    <Dialog
      title="Settings"
      size="medium"
      onClose={onClose}
      locked={busy}
      actions={
        <Button tone="black" onClick={done} disabled={busy || invalid.length > 0}>
          Done
        </Button>
      }
    >
      <div>
        <Stepper
          label="Upload limit"
          value={upload}
          invalid={settings !== undefined && limit === undefined}
          disabled={!settings || busy}
          onChange={setUpload}
          onStep={(direction) =>
            setUpload(uploadText(stepUpload(limit ?? settings?.uploadLimitKbps ?? least, direction, least)))
          }
          onLeave={() => limit !== undefined && setUpload(uploadText(limit))}
        />
        <Stepper
          label="Downloads at once"
          value={active}
          invalid={settings !== undefined && count === undefined}
          disabled={!settings || busy}
          onChange={setActive}
          onStep={(direction) => setActive(String(stepActive(count ?? settings?.maxActive ?? 1, direction)))}
        />
        <Switch
          label="Open magnet links and .torrent files"
          on={links}
          onFlip={() => setLinks(!links)}
          disabled={settings?.links == null || busy}
        />
      </div>
      {[...invalid, ...sentences].map((sentence) => (
        <Notice key={sentence} tone="soft">
          {sentence}
        </Notice>
      ))}
      {error && (
        <div role="alert">
          <Notice tone="held">{error}</Notice>
        </div>
      )}
    </Dialog>
  );
}
