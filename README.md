# Hub AJAZZ + Delux

Edição Windows em Rust com a interface do Hub de periféricos.

- **AJAZZ AK680 MAX com fio e RGB.** O suporte de hardware está direcionado ao USB 0C45:80B2. Inclui leitura e gravação do ponto de atuação, perfis locais e atalhos, seleção de efeitos, ajuste de brilho e velocidade, prévia interativa e cor individual por tecla. O protocolo público cobre essa identificação USB. Outras variantes precisam ser identificadas primeiro. As animações da prévia são aproximações.
- **Delux M800DB 2022 (3325/3335).** O driver oficial desta revisão procura o cabo USB `248A:5B2E` e o receptor `248A:5B2F`. O hub identifica esses dispositivos. Os ajustes de sensibilidade, botões, iluminação e a porcentagem da bateria ainda precisam ser implementados e validados nessa revisão.
- O aplicativo e seus perfis têm identificação própria. O comando `--identificar-delux` lista as interfaces da revisão 2022 sem gravar configurações.

## Executar e compilar

Baixe o instalador para Windows na página **Releases**. Por padrão, ele cria um atalho na área de trabalho e abre o hub ao entrar no Windows. O executável portátil também está disponível.

O tema S.T.A.L.K.E.R. usa cenários originais, fundos desfocados nos cartões e transições ao abrir cada periférico. Em **Menu → Configurações** ficam as opções de tema, abertura com o Windows e atalho na área de trabalho. A mesma tela lista as versões e as fontes das integrações.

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
