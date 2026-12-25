// The gallery section of every part, under the name `design/` exports it with. A test fails for a part left out.

import type { ComponentType } from "react";
import {
  CardStates,
  EmptyAreaStates,
  FigureStates,
  FileListStates,
  HeadingStates,
  NoticeStates,
  StatusLineStates,
} from "./boxes.tsx";
import { ButtonStates, FilterCardStates, IconButtonStates, IconStates } from "./controls.tsx";
import { CheckpointStates, JobRowStates, ProgressBarStates, SpeedCurveStates, StateIconStates } from "./jobs.tsx";

export const PARTS = {
  Icon: IconStates,
  Button: ButtonStates,
  IconButton: IconButtonStates,
  Card: CardStates,
  Heading: HeadingStates,
  ProgressBar: ProgressBarStates,
  Notice: NoticeStates,
  StateIcon: StateIconStates,
  FilterCard: FilterCardStates,
  JobRow: JobRowStates,
  Figure: FigureStates,
  SpeedCurve: SpeedCurveStates,
  Checkpoint: CheckpointStates,
  FileList: FileListStates,
  StatusLine: StatusLineStates,
  EmptyArea: EmptyAreaStates,
} satisfies Record<string, ComponentType>;
