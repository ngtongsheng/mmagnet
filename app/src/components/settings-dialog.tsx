// Settings: the limits, downloads at once, keeping the PC awake, and whether links and .torrent files open mmagnet.
// Done saves what was changed, Escape saves nothing.

import { Button, Dialog, Stack, Switch } from "@ngtongsheng/design-system";
import { useCallback, useEffect, useState } from "react";
import { problemText, readSettings, type Settings, saveSettings } from "../api.ts";
import { DialogError } from "../design/dialog-error.tsx";
import { Paragraph } from "../design/paragraph.tsx";
import { SettingRow } from "../design/setting-row.tsx";
import { Stepper } from "../design/stepper.tsx";
import {
  downloadText,
  readDownload,
  readNumber,
  stepActive,
  stepDownload,
  stepUpload,
  uploadText,
} from "../settings-values.ts";

export function SettingsDialog({ onClose }: { onClose: () => void }) {
  const [settings, setSettings] = useState<Settings>();
  const [upload, setUpload] = useState("");
  const [active, setActive] = useState("");
  const [download, setDownload] = useState("");
  const [awake, setAwake] = useState(false);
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
    setDownload(downloadText(read.downloadLimitKbps));
    setAwake(read.keepAwake);
    setLinks(read.links ?? false);
    setSentences([...new Set([...told, ...read.notes])]);
  }, []);

  useEffect(() => {
    load([]).catch((reason) => setError(problemText(reason)));
  }, [load]);

  const least = settings?.minUploadLimitKbps ?? 1;
  const limit = readNumber(upload, least);
  const count = readNumber(active, 1);
  const leastDownload = settings?.minDownloadLimitKbps ?? 1;
  const downloadLimit = readDownload(download, leastDownload);
  const stepDownloadLimit = (direction: 1 | -1) => {
    const from = downloadLimit === undefined ? (settings?.downloadLimitKbps ?? null) : downloadLimit;
    setDownload(downloadText(stepDownload(from, direction)));
  };
  const invalid = [
    settings && downloadLimit === undefined && `The download limit is None or a number from ${leastDownload} KB/s.`,
    settings && limit === undefined && `The upload limit is a number from ${least} KB/s.`,
    settings && count === undefined && "Downloads at once is a number from 1.",
  ].filter((problem) => typeof problem === "string");

  const done = async () => {
    if (!settings) return onClose();
    const change = {
      uploadLimitKbps: limit === settings.uploadLimitKbps ? null : (limit ?? null),
      maxActive: count === settings.maxActive ? null : (count ?? null),
      downloadLimit:
        downloadLimit === undefined || downloadLimit === settings.downloadLimitKbps ? null : { kbps: downloadLimit },
      keepAwake: awake === settings.keepAwake ? null : awake,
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

  const awakeLabel = "Keep the PC awake while downloading";
  const linksLabel = "Open magnet links and .torrent files";

  return (
    <Dialog
      title="Settings"
      onClose={onClose}
      locked={busy}
      answers={<Button label="Done" onClick={done} disabled={busy || invalid.length > 0} />}
    >
      <Stack gap={8}>
        <Stepper
          label="Download limit"
          value={download}
          invalid={settings !== undefined && downloadLimit === undefined}
          disabled={!settings || busy}
          onChange={setDownload}
          onStep={stepDownloadLimit}
          onLeave={() => downloadLimit !== undefined && setDownload(downloadText(downloadLimit))}
        />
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
        <SettingRow label={awakeLabel}>
          <Switch label={awakeLabel} on={awake} onFlip={() => setAwake(!awake)} disabled={!settings || busy} />
        </SettingRow>
        <SettingRow label={linksLabel}>
          <Switch
            label={linksLabel}
            on={links}
            onFlip={() => setLinks(!links)}
            disabled={settings?.links == null || busy}
          />
        </SettingRow>
      </Stack>
      {[...invalid, ...sentences].map((sentence) => (
        <Paragraph key={sentence} tone="soft">
          {sentence}
        </Paragraph>
      ))}
      {error && <DialogError>{error}</DialogError>}
    </Dialog>
  );
}
