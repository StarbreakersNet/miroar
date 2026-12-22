import { expect, test } from "vitest";
import { baskulCommands, DEFAULT_BASKUL_PATH } from "@/utils/baskul";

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
