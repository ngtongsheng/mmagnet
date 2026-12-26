// Settings: the limits, downloads at once, keeping the PC awake, and whether links and .torrent files open mmagnet.
// Done saves what was changed, Escape saves nothing.

import { Button, Dialog, Message, Paragraph, SettingRow, Stack, Stepper, Switch } from "@ngtongsheng/design-system";
import { useCallback, useEffect, useState } from "react";
import { problemText, readSettings, type Settings, saveSettings } from "../api.ts";
import { activeRules, downloadRules, downloadText, uploadRules, uploadText } from "../settings-values.ts";
import "./settings-dialog.css";

export function SettingsDialog({ onClose }: { onClose: () => void }) {
  const [settings, setSettings] = useState<Settings>();
  const [upload, setUpload] = useState(0);
  const [active, setActive] = useState(0);
  const [download, setDownload] = useState<number | null>(null);
  const [awake, setAwake] = useState(false);
  const [links, setLinks] = useState(false);
  const [busy, setBusy] = useState(false);
  const [sentences, setSentences] = useState<string[]>([]);
  const [error, setError] = useState<string>();

  // `told` is what a Save had to say; it stays above the notes of the links.
  const load = useCallback(async (told: string[]) => {
    const read = await readSettings();
    setSettings(read);
    setUpload(read.uploadLimitKbps);
    setActive(read.maxActive);
    setDownload(read.downloadLimitKbps);
    setAwake(read.keepAwake);
    setLinks(read.links ?? false);
    setSentences([...new Set([...told, ...read.notes])]);
  }, []);

  useEffect(() => {
    load([]).catch((reason) => setError(problemText(reason)));
  }, [load]);

  const done = async () => {
    if (!settings) return onClose();
    const change = {
      uploadLimitKbps: upload === settings.uploadLimitKbps ? null : upload,
      maxActive: active === settings.maxActive ? null : active,
      downloadLimit: download === settings.downloadLimitKbps ? null : { kbps: download },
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
      closesOutside={false}
      locked={busy}
      answers={<Button label="Done" onClick={done} disabled={busy} />}
    >
      <Stack gap={8}>
        <SettingRow label="Download limit">
          <div className="settings-stepper">
            <Stepper
              label="Download limit"
              text={settings ? downloadText(download) : ""}
              {...downloadRules(settings?.minDownloadLimitKbps ?? 1, download)}
              onSend={({ kbps }) => setDownload(kbps)}
              disabled={!settings || busy}
            />
          </div>
        </SettingRow>
        <SettingRow label="Upload limit">
          <div className="settings-stepper">
            <Stepper
              label="Upload limit"
              text={settings ? uploadText(upload) : ""}
              {...uploadRules(settings?.minUploadLimitKbps ?? 1, upload)}
              onSend={setUpload}
              disabled={!settings || busy}
            />
          </div>
        </SettingRow>
        <SettingRow label="Downloads at once">
          <div className="settings-stepper">
            <Stepper
              label="Downloads at once"
              text={settings ? String(active) : ""}
              {...activeRules(active)}
              onSend={setActive}
              disabled={!settings || busy}
            />
          </div>
        </SettingRow>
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
      {sentences.map((sentence) => (
        <Paragraph key={sentence} tone="soft">
          {sentence}
        </Paragraph>
      ))}
      {error && <Message tone="failed" lines={[error]} />}
    </Dialog>
  );
}
