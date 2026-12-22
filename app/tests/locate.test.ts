import { expect, test } from "vitest";
import { BASKUL_RETURN_ARGUMENTS } from "@/utils/baskul";
import { DEFAULT_MIROAR_PATH, locateCommand } from "@/utils/locate";

test("any tool gets the command, with its own values", () => {
  expect(
    locateCommand("/Applications/My tools/miroar", { host: "HOST", x: "X", y: "Y", display: "2" })
  ).toBe(`'/Applications/My tools/miroar' locate "HOST" --at "X,Y" --display "2"`);
});

test("Baskul gives the point that the cursor left on the host", () => {
  expect(locateCommand(DEFAULT_MIROAR_PATH, BASKUL_RETURN_ARGUMENTS)).toBe(
    `${DEFAULT_MIROAR_PATH} locate "$BASKUL_FROM" --at "$BASKUL_FROM_X,$BASKUL_FROM_Y" --display "$BASKUL_FROM_DISPLAY"`
  );
});
