# Calculadora

Calculadora básica para Linux hecha en Rust puro con motor gráfico propio sobre Wayland (`calc-wayland`), sin dependencias de GTK4, Cairo, Pango ni GLib. La ventana tiene un teclado circular de cuatro columnas, esquinas redondeadas de 37 px con contorno exterior sutil y muestra el resultado mientras escribes. Al cerrar termina el proceso y se borran las últimas diez operaciones del historial.

![La calculadora muestra 170 al descontar el 15 % de 200](captura.png)

## Uso

- Escribe con el teclado normal o numérico. Tanto el punto como la coma introducen decimales.
- Pulsa Enter para calcular, Retroceso para borrar un carácter, C o Supr para limpiar y Esc para cerrar.
- Abre el reloj para reutilizar un resultado de la sesión.
- Para descontar el 15 % de 200, escribe `200-15%` y pulsa Enter. El resultado es 170. Con `200*15%` obtienes 30.

Se usa aritmética decimal de precisión limitada mediante `rust_decimal`. Las divisiones periódicas se redondean. Las expresiones largas se recortan por la izquierda en pantalla. Pasa el puntero sobre el texto para consultarlas completas.

## Compilar e instalar

Solo necesitas Rust estable reciente y Cargo (sin dependencias de GTK4).

```sh
cargo test --release --locked
./install.sh
```

Busca **Calculadora** en el menú de aplicaciones. El instalador coloca el ejecutable en `~/.local/bin` y registra un lanzador y un icono en el directorio de datos del usuario. Puedes ejecutar `cargo run --release --locked` sin instalar.

## Medir la apertura

```sh
target/release/veloz --bench
```

Esta opción abre la ventana, imprime el tiempo desde el inicio de la función principal hasta el primer cuadro enviado a Wayland y sale.

## Desinstalar

```sh
data="${XDG_DATA_HOME:-$HOME/.local/share}"
rm -f "$HOME/.local/bin/veloz" "$data/applications/veloz.desktop" "$data/icons/hicolor/512x512/apps/veloz.png"
```
