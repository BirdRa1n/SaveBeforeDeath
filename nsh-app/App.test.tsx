// A raiz Rust testada a partir do TypeScript: `nsh test` abre o app headless.
import { expect, open, test } from "nsh/test";

test("mostra o cabeçalho e o cadastro", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("SaveBeforeDeath");
  expect(app.texts()).toContain("Adicionar");
  expect(app.texts()).toContain("Sincronizar tudo");
});
