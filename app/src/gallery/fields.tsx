// What is typed into, chosen from and ticked.

import { useState } from "react";
import { PickRow } from "../design/pick-row.tsx";
import { TextField } from "../design/text-field.tsx";
import { TickRow } from "../design/tick-row.tsx";
import { State, States } from "./state.tsx";

const LONG = "The.Complete.Public.Domain.Film.Collection.1920-1929.Remastered.2160p.HEVC-archive.example.torrent";
const press = () => {};

export function TextFieldStates() {
  const [typed, setTyped] = useState("");
  return (
    <States ground="surface">
      <State name="empty" width={550}>
        <TextField label="Empty" value={typed} placeholder="Paste a magnet link" onChange={setTyped} />
      </State>
      <State name="with its label shown" width={550}>
        <TextField label="SHA-256, if the site gives one" captioned value="" placeholder="Optional" onChange={press} />
      </State>
      <State name="read-only, too long" width={340}>
        <TextField label="Read-only" value={`magnet:?xt=urn:btih:${"88594aaacbde40ef3e25".repeat(2)}`} />
      </State>
    </States>
  );
}

export function PickRowStates() {
  return (
    <States ground="surface">
      {[true, false].map((selected) => (
        <State key={String(selected)} name={selected ? "selected" : "not selected"} width={550}>
          <PickRow
            icon="download"
            name="cosmos-laundromat.torrent"
            text="2 minutes ago"
            selected={selected}
            onPick={press}
          />
        </State>
      ))}
      <State name="long name" width={340}>
        <PickRow icon="download" name={LONG} text="yesterday" selected={false} onPick={press} />
      </State>
      {(["done", "idle"] as const).map((tone) => (
        <State key={tone} name={`selected, ${tone}`} width={550}>
          <PickRow icon="shield" name="WireGuard" text="Connected" tone={tone} selected onPick={press} />
        </State>
      ))}
      <State name="a reason at the right" width={550}>
        <PickRow
          icon="plug"
          name="WireGuard"
          text={'The VPN adapter "WireGuard" has no address.'}
          selected={false}
          onPick={press}
        />
      </State>
    </States>
  );
}

export function TickRowStates() {
  return (
    <States ground="surface">
      {[true, false].flatMap((on) =>
        [undefined, "Will be held"].map((badge) => (
          <State key={`${on} ${badge}`} name={`${on ? "on" : "off"}${badge ? ", with a badge" : ""}`} width={570}>
            <TickRow name="bbb-codec-setup.exe" badge={badge} size="4.1 MB" on={on} onFlip={press} />
          </State>
        )),
      )}
      <State name="long name" width={340}>
        <TickRow name={LONG} size="4.2 GB" on onFlip={press} />
      </State>
      <State name="off, likely junk" width={570}>
        <TickRow name="sample.mkv" note="Likely junk, sample" size="41 MB" on={false} onFlip={press} />
      </State>
      <State name="both badges, long name" width={570}>
        <TickRow
          name={LONG}
          badge="Will be held"
          note="Likely junk, web link"
          size="4.1 MB"
          on={false}
          onFlip={press}
        />
      </State>
      {[true, false].map((on) => (
        <State key={`words ${on}`} name={`a choice in words, ${on ? "on" : "off"}`} width={470}>
          <TickRow name="Also move tears-of-steel.torrent to the Recycle Bin" on={on} onFlip={press} />
        </State>
      ))}
      <State name="a choice in words, long" width={340}>
        <TickRow name={`Also move ${LONG} to the Recycle Bin`} on onFlip={press} />
      </State>
    </States>
  );
}
