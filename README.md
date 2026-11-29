# Hub AJAZZ + Delux

Edição Windows em Rust com a interface do Hub de periféricos.

- **AJAZZ AK680 MAX com fio e RGB.** O suporte de hardware está direcionado ao USB 0C45:80B2. Inclui leitura e gravação do ponto de atuação, perfis locais e atalhos, seleção de efeitos, ajuste de brilho e velocidade, prévia interativa e cor individual por tecla. O protocolo público cobre essa identificação USB. Outras variantes precisam ser identificadas primeiro. As animações da prévia são aproximações.
- **Delux M800DB 2022 (3325/3335).** Reaproveita a integração validada do hub anterior para o receptor 258A:002F e o cabo 258A:002E. Sensibilidade, botões, iluminação e bateria seguem os recursos e as leituras da variante conectada. A faixa fica no monitor secundário e passa ao principal quando o Windows retira a barra secundária.
- O aplicativo e seus perfis têm identificação própria. Ao rodar os dois hubs neste PC, o monitor de bateria do original tem prioridade na barra para evitar duas faixas.

## Executar e compilar

Baixe o executável para Windows na página **Releases**. A opção **Tema S.T.A.L.K.E.R.** no menu lateral alterna o visual e salva a preferência localmente.

Para compilar, use Rust no Windows com a ferramenta de recursos do compilador disponível no PATH. No alvo MSVC use o Windows SDK com `rc.exe`. No alvo GNU use MinGW-w64 com `windres` e o linker do mesmo toolchain.

```powershell
cargo build --release --locked
```

A saída padrão é `target/release/hub-ajazz-delux.exe`.

## Validação do teclado

O AK680 MAX ainda precisa ser testado fisicamente nesta edição. Rapid Trigger, remapeamento, macros, calibração e teclas avançadas aguardam validação. Para essas opções, use o configurador oficial enquanto isso. A edição não inclui atualização de firmware.

## Fontes

- [Delux M800DB 2022, página oficial](https://www.deluxworld.com/en-service-12.html?gl=100)
- [Imagem de catálogo da variante ABS Black do AK680 MAX](https://www.mechlands.com/products/ajazz-ak680-max)
- [Protocolo público do AK680 MAX com fio e RGB](https://github.com/shorekeeper/ajazzdesktopify)
