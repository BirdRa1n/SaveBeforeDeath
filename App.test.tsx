// A raiz Rust testada a partir do TypeScript: `nsh test` abre o app headless.
import { expect, open, test } from "nsh/test";

test("mostra o cabeçalho e o cadastro", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("SaveBeforeDeath");
  expect(app.texts()).toContain("Adicionar");
  expect(app.texts()).toContain("Sincronizar tudo");
});

test("configurações mostram a verificação de atualizações", async () => {
  const app = await open(".");
  await app.press("Configurações");
  // O botão ao lado alterna entre "Verificar atualizações" e "Verificando…"
  // (a verificação roda ao abrir o app), então só a opção é conferida.
  expect(app.texts()).toContain("Verificar atualizações automaticamente");
});
