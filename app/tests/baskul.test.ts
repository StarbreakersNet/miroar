import { expect, test } from "vitest";
import {
  baskulCommands,
  baskulReturnCommand,
  DEFAULT_BASKUL_PATH,
  DEFAULT_MIROAR_PATH,
} from "@/utils/baskul";

test("control is taken where the picture was clicked", () => {
  const { take, release } = baskulCommands(DEFAULT_BASKUL_PATH);
  expect(take).toBe(
    `${DEFAULT_BASKUL_PATH} switch "$MIROAR_HOST_ALIAS" --at "$MIROAR_X,$MIROAR_Y" --display "$MIROAR_DISPLAY" --no-bubble`
  );
  expect(release).toBe(`${DEFAULT_BASKUL_PATH} switch here`);
});

test("a path the shell would split or run is quoted", () => {
  const { release } = baskulCommands("/Applications/Kevin's $(tools)/baskul");
  expect(release).toBe("'/Applications/Kevin'\\''s $(tools)/baskul' switch here");
});

test("Miroar is asked for the point that the cursor left on the host", () => {
  expect(baskulReturnCommand(DEFAULT_MIROAR_PATH)).toBe(
    `${DEFAULT_MIROAR_PATH} locate "$BASKUL_FROM" --at "$BASKUL_FROM_X,$BASKUL_FROM_Y" --display "$BASKUL_FROM_DISPLAY"`
  );
  expect(baskulReturnCommand("/Applications/My tools/miroar")).toMatch(
    /^'\/Applications\/My tools\/miroar' locate /
  );
});
