# Cuestionarios en tus tarjetas

**Otros idiomas:** [English](../en/quizzes.md) · [Українська](../uk/quizzes.md) · [Русский](../ru/quizzes.md)

Tu asistente de IA puede escribir preguntas de práctica en tus tarjetas. Son los **cuestionarios de
autor**: pertenecen a la tarjeta y, en la app, los tres primeros tipos de abajo sustituyen al ejercicio automático del mismo
tipo. En lugar de opciones incorrectas al azar, recibes preguntas cercanas a la respuesta correcta, con
opciones difíciles pero justas.

## Cómo funciona

Se admiten siete tipos. Los tres primeros sustituyen al ejercicio automático del mismo tipo:

- **Opción única** (de 2 a 6 opciones, exactamente una correcta). Sustituye al automático «elige el significado».
- **Ordenar** (de 2 a 12 palabras o fragmentos, más hasta 4 palabras señuelo). Sustituye al automático «construye la frase».
- **Respuesta escrita** (de 1 a 5 respuestas aceptadas). Sustituye al automático «traduce y escribe».

Otros cuatro tipos son **solo de autor**: la app no tiene una versión automática, así que no sustituyen
nada. Se añaden a la rotación de la tarjeta, junto a sus otros cuestionarios:

- **Selección múltiple** (de 2 a 6 opciones, al menos una correcta). Para datos con varias respuestas correctas.
- **Verdadero o falso** (una afirmación y si es verdadera). Para una afirmación clara o un error frecuente.
- **Rellenar huecos** (de 1 a 10 huecos en el texto, escritos `{{c1::respuesta}}` o `{{c1::respuesta::pista}}`;
  la respuesta tiene hasta 100 caracteres y la pista hasta 60). Sirve en frases y en código.
- **Emparejar** (de 2 a 6 pares, una línea por lado, sin lados repetidos). Para término y definición, palabra y traducción.

En la app respondes, pulsas **Check** (Comprobar) y después se muestra la explicación del ejercicio, así
que escríbela o pídela. Una tarjeta admite hasta 10 cuestionarios. Las tarjetas sin cuestionarios de autor
conservan los automáticos.

**Conviene saber:**

- El asistente envía los cuestionarios de una tarjeta como una lista completa. Para añadir uno, primero
  lee la tarjeta y reenvía también los que ya tiene, para que no se pierda nada.
- Los cuestionarios copian el anverso y el reverso de la tarjeta. Si cambias el texto, pide que reescriba
  sus cuestionarios.
- Las opciones incorrectas nunca incluyen una segunda respuesta correcta: un sinónimo o una variante que
  tu idioma no distingue va a las respuestas aceptadas de una respuesta escrita.

## Instrucciones listas para pegar

### 1. Añadir cuestionarios a un mazo que ya tienes

En tu app de IA elige el prompt `add_quizzes` (menú `/` o botón «prompts») e indica el id del catálogo.
Si no, escribe:

```text
Usa el prompt add_quizzes para mi catálogo "Inglés para viajar" (id del catálogo <uuid>). Haz 10
tarjetas cada vez y enséñame cada tanda antes de guardarla.
```

Tools: `list_cards` → `update_card` (o el prompt `add_quizzes`).

### 2. Opciones difíciles para un mazo de idiomas

```text
Para cada tarjeta de mi mazo "Inglés para viajar" escribe una pregunta de opción única que pregunte el
significado de la frase en inglés. Da de 3 a 5 opciones incorrectas en español que sean plausibles: misma
longitud y registro, y cada una cambia solo una cosa (una palabra, la persona, una negación, un falso
amigo). Nunca una segunda traducción correcta. Añade una explicación breve. Haz 10 tarjetas y espera mi
visto bueno.
```

Tools: `list_cards` → `update_card`.

### 3. Ordenar las palabras

```text
Para las frases de mi mazo "Inglés para viajar" añade un ejercicio de ordenar: las palabras en inglés en
el orden correcto, más de 2 a 4 palabras señuelo que los alumnos confunden con ellas (por ejemplo "was"
por "were"). La instrucción en español y el significado en español en negrita. Enséñame las primeras 5
tarjetas antes de seguir.
```

Tools: `list_cards` → `update_card`.

### 4. Respuesta escrita (traducción, hueco, formas verbales)

```text
Añade un ejercicio de respuesta escrita a cada tarjeta de mi mazo "Verbos en inglés". Pídeme traducir
la frase al inglés e incluye todas las formas aceptadas (por ejemplo, el pasado simple y el present perfect
cuando ambos encajen). En las tarjetas con verbo, pide también la forma verbal que falta, con la frase en
negrita y una explicación de una línea sobre el tiempo verbal.
```

Tools: `list_cards` → `update_card`.

### 5. Solo las tarjetas que aún no tienen cuestionarios

```text
En mi mazo "Inglés para viajar" busca las tarjetas que todavía no tienen cuestionarios y escríbelos solo
para ellas: una pregunta de significado con opciones incorrectas plausibles, un ejercicio de ordenar y una
respuesta escrita. No toques las tarjetas que ya los tienen. Al final dime cuántas tarjetas hiciste y
cuántas saltaste.
```

Tools: `list_cards` → `update_card`.

### 6. Corregir o sustituir el cuestionario de una tarjeta

```text
En mi mazo "Inglés para viajar", tarjeta "Where is the station?": las opciones incorrectas de su pregunta
de significado son demasiado fáciles. Lee la tarjeta, sustituye ese cuestionario por uno más difícil (mismo
idioma y longitud, un detalle cambiado en cada opción incorrecta) y deja los demás cuestionarios como están.
```

Tools: `get_card` → `update_card`.

### 7. Un mazo nuevo con cuestionarios incluidos

```text
Crea un mazo de EngrAmo "Inglés en el restaurante" con 12 frases útiles (inglés en el anverso, español
en el reverso, diccionario para las palabras clave). Da a cada tarjeta de 2 a 3 cuestionarios: una pregunta
de significado con opciones incorrectas plausibles, un ejercicio de ordenar con señuelos y una respuesta
escrita. Añade una explicación a cada uno.
```

Tools: `generate_catalog_with_cards` (tarjetas con `quizzes`). Para añadir cuestionarios a un mazo que ya tienes, usa la instrucción 1.

### 8. Selección múltiple y verdadero o falso

```text
En cada tarjeta de mi mazo "Biología: la célula" añade un cuestionario de selección múltiple (de 4 a 5
opciones, al menos dos correctas, opciones incorrectas plausibles) cuando el reverso enumere varios
datos, y uno de verdadero o falso con una afirmación clara; que las afirmaciones falsas sean errores
típicos. Escribe la instrucción en español, la afirmación en negrita y una explicación de una línea.
Haz 10 tarjetas y espera mi OK.
```

Tools: `list_cards` → `update_card`.

### 9. Rellenar huecos

```text
En mi mazo "Verbos en inglés" añade un cuestionario de rellenar huecos a cada tarjeta que tenga una
frase de ejemplo: deja la forma verbal como {{c1::...}} y pon en la pista un significado breve en español de la palabra tapada,
por ejemplo "Yesterday I {{c1::ate::comer}} paella." En mi mazo "Rust básico" deja en blanco las
palabras clave de los ejemplos de código. De 1 a 3 huecos por cuestionario y una explicación de cada
respuesta.
```

Tools: `list_cards` → `update_card`.

### 10. Emparejar

```text
Para mi mazo "Inglés para viajar" agrupa las tarjetas en conjuntos de 4 a 5 palabras relacionadas
(comida, transporte, hotel) y añade un cuestionario de emparejar por conjunto en la primera tarjeta:
la palabra en inglés a la izquierda, el español a la derecha, sin lados repetidos. Enséñame los
conjuntos antes de guardar.
```

Tools: `list_cards` → `update_card`.

## Revisa y mejora tus cuestionarios

Los cuestionarios que escribiste antes (o que te escribió una IA) no siempre son buenos. Pide al asistente que los mire como los vería un estudiante: muestra cada cuestionario con las respuestas correctas marcadas, señala los débiles y, solo cuando dices que sí, los reescribe o los borra. Nada cambia sin tu aprobación.

```text
Revisa los cuestionarios de mi mazo "Verbos en inglés" y dime cuáles no sirven.
```

```text
Enséñame los cuestionarios de esta tarjeta.
```

Tools: `preview_quizzes`, `check_quizzes` → `update_card`. El prompt `review_quizzes` hace toda la revisión.

[Volver a las guías de configuración](README.md)
