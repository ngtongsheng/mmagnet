// What is chosen from and ticked.

import { plug, shield } from "../design/icon.tsx";
import { PickRow } from "../design/pick-row.tsx";
import { ReviewRow } from "../design/review-row.tsx";
import { TickRow } from "../design/tick-row.tsx";
import { State, States } from "./state.tsx";

const LONG = "The.Complete.Public.Domain.Film.Collection.1920-1929.Remastered.2160p.HEVC-archive.example.torrent";
const press = () => {};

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
      {(["done", "idle", "warning"] as const).map((tone) => (
        <State key={tone} name={`selected, ${tone}`} width={550}>
          <PickRow icon={shield} name="WireGuard" text="Connected" tone={tone} selected onPick={press} />
        </State>
      ))}
      <State name="opens more rows" width={550}>
        <PickRow icon="chevron-down" name="My VPN is not listed" text="" selected={false} expanded onPick={press} />
      </State>
      <State name="a reason at the right" width={550}>
        <PickRow
          icon={plug}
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
            <TickRow name="bbb-codec-setup.exe" badge={badge} text="4.1 MB" on={on} onFlip={press} />
          </State>
        )),
      )}
      <State name="long name" width={340}>
        <TickRow name={LONG} text="4.2 GB" on onFlip={press} />
      </State>
      <State name="off, likely junk" width={570}>
        <TickRow name="sample.mkv" note="Likely junk, sample" text="41 MB" on={false} onFlip={press} />
      </State>
      <State name="both badges, long name" width={570}>
        <TickRow
          name={LONG}
          badge="Will be held"
          note="Likely junk, web link"
          text="4.1 MB"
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

export function ReviewRowStates() {
  const tag = (text: string) => ({ kind: "tag" as const, text });
  const words = (text: string) => ({ kind: "words" as const, text });
  return (
    <States ground="surface">
      <State name="on" width={570}>
        <ReviewRow name="Cosmos Laundromat" size="5.9 GB" on onFlip={press} onOpen={press} />
      </State>
      <State name="on, not all files" width={570}>
        <ReviewRow
          name="Sintel (2010) 4K"
          note={words("2 of 4 files")}
          size="8.2 GB"
          on
          onFlip={press}
          onOpen={press}
        />
      </State>
      <State name="waiting" width={570}>
        <ReviewRow name="Magnet link 88594aaa" note={words("Getting the list")} on onFlip={press} />
      </State>
      <State name="a repeat" width={570}>
        <ReviewRow
          name="Tears of Steel"
          note={tag("Already downloaded")}
          size="6.3 GB"
          on={false}
          onFlip={press}
          onOpen={press}
        />
      </State>
      <State name="locked" width={570}>
        <ReviewRow name="Big Buck Bunny" note={tag("In the list")} size="696 MB" on={false} locked onFlip={press} />
      </State>
      <State name="failed, long name" width={570}>
        <ReviewRow
          name={LONG}
          note={{ kind: "problem", text: "No peer sent the file list within 60 seconds." }}
          on={false}
          locked
          onFlip={press}
        />
      </State>
    </States>
  );
}
