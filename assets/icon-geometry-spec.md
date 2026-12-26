# Geometria aprovada dos ícones — hardware-battery

## Logo do aplicativo (`hardware-battery.ico`)

Todas as medidas abaixo são coordenadas normalizadas do canvas quadrado, origem no canto inferior esquerdo. Desenhar em 4× o tamanho físico final, compor em alfa premultiplicado e reduzir por média de área 4×4. O fundo fora da silhueta permanece transparente (`RGBA 0,0,0,0`). Não adicionar sombra, gradiente ou textura.

| Elemento | Geometria normalizada | Parâmetros |
|---|---|---|
| Corpo externo | x `0.120..0.820`, y `0.220..0.780` | raio `0.105`; preenchimento petróleo `#172B3A` / RGBA `(23,43,58,255)` |
| Terminal positivo | x `0.820..0.920`, y `0.400..0.600` | raio `0.035`; preenchimento petróleo; união visual sobre o corpo |
| Célula interna | x `0.205..0.735`, y `0.305..0.695` | raio `0.045`; teal `#2D7D83` / RGBA `(45,125,131,255)` |
| Pulso | polilinha `(0.245,0.500) → (0.365,0.500) → (0.415,0.615) → (0.485,0.385) → (0.535,0.500) → (0.695,0.500)` | coral `#F08B6E` / RGBA `(240,139,110,255)`; largura `0.055` do canvas; junções e pontas redondas |

O ICO contém PNG RGBA de 32 bits nos tamanhos físicos exatos `16, 20, 24, 32, 40, 48, 64, 128, 256`. Cada frame é rasterizado diretamente pelo mesmo desenho vetorial em 4×, não redimensionado a partir de outro frame.

## Ícone dinâmico da bandeja

O renderizador mantém a silhueta de bateria e substitui o pulso interno pela contagem. O contorno usa o mesmo corpo e terminal acima. A célula interna ocupa `x 0.205..0.735`, `y 0.305..0.695`. Contagem centralizada opticamente no centro `(0.470,0.500)`, com fonte sans bold de traço quadrado, altura de glifo `0.31` do canvas para um dígito; para `4+`, altura `0.25`, espaçamento `0.025` e largura máxima `0.43`. Formas de dígitos são polígonos de sete segmentos com espessura `0.055`, terminais redondos:

- **0:** segmentos superior, superior-esquerdo, superior-direito, inferior-esquerdo, inferior-direito e inferior; sem segmento central.
- **1:** somente os dois segmentos direitos, unidos no meio.
- **2:** superior, superior-direito, central, inferior-esquerdo e inferior.
- **3:** superior, superior-direito, central, inferior-direito e inferior.
- **4+:** glifos `4` e `+` centrados como par; o `4` usa superior-esquerdo, superior-direito, central e inferior-direito; o `+` usa hastes vertical/horizontal de espessura `0.045`.

### Severidade e estados

A área preenchida da célula usa a cor de estado. Cor do contorno/terminal e contraste do dígito variam pelo tema do fundo da taskbar:

| Estado | Célula RGB/RGBA | Contorno em taskbar clara | Contorno em taskbar escura | Dígito |
|---|---|---|---|---|
| Sem dispositivos / neutro | `#87939B` / `(135,147,155,255)` | `#172B3A` / `(23,43,58,255)` | `#F4F0E8` / `(244,240,232,255)` | mesma cor do contorno |
| Saudável | `#2EAA69` / `(46,170,105,255)` | `#172B3A` | `#F4F0E8` | mesma cor do contorno |
| Baixa | `#E8A52A` / `(232,165,42,255)` | `#172B3A` | `#F4F0E8` | mesma cor do contorno |
| Crítica | `#D84B4B` / `(216,75,75,255)` | `#172B3A` | `#F4F0E8` | mesma cor do contorno |

Todas as cores opacas acima têm alfa `255`; áreas externas e cantos antialiasados usam alfa proporcional à cobertura. A lógica de transição saudável/baixa/crítica continua sendo a regra de domínio configurável existente, sem limiar novo neste documento.

### Indicador de carregamento

Raio sem preenchimento, traço arredondado marfim `(244,240,232,255)`, em taskbar escura; petróleo `(23,43,58,255)` em clara. Polilinha normalizada `(0.785,0.215) → (0.690,0.340) → (0.785,0.340) → (0.720,0.475)`, espessura `0.045`. Fica no canto inferior direito da célula, afastado `0.025` do dígito. Com 16 px, rasterizar junto dos demais elementos em supersampling 4× e reduzir por área; se houver colisão em teste de pixel, priorizar a contagem e posicionar o raio no canto exterior inferior direito do corpo, sem cobrir o terminal.

## Regras de DPI e rasterização

Os tamanhos físicos do ICO são 16/20/24/32/40/48/64/128/256 px. O shell escolhe o frame mais próximo para escalas de 100%, 125%, 150% e 200%; não ampliar o frame 16 px como fonte. Rasterização em 4× com RGBA premultiplicado evita halos no downsampling; usar filtro de área uma única vez. A exportação deve preservar transparência verdadeira e canal alfa no PNG dentro do ICO.
