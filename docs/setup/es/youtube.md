# Tarjetas a partir de un vídeo de YouTube

**Otros idiomas:** [English](../en/youtube.md) · [Українська](../uk/youtube.md) · [Русский](../ru/youtube.md)

Tu asistente de IA puede convertir un vídeo de YouTube en un mazo de tarjetas con clips. Cada tarjeta
reproduce su propio fragmento corto del vídeo, con la frase en el anverso, la traducción en el reverso
y un pequeño diccionario de las palabras clave. Aprendes las frases con habla real, con la voz y el
ritmo reales.

## Cómo funciona

1. **Subtítulos.** Lo más fiable, para cualquier asistente: pega los subtítulos. En YouTube, abre la
   descripción del vídeo y pulsa **Mostrar transcripción**, luego copia el texto. También sirve un
   archivo `.srt` o `.vtt`. Los asistentes que pueden ver vídeos (por ejemplo, Gemini) a veces escriben
   los subtítulos solo con el enlace, pero no siempre (por ejemplo, pueden negarse con canciones).
2. **Elige las líneas.** El asistente te muestra una lista numerada de clips (`#3  0:41–0:44  ...`).
   Responde con «todos», números («1–12, 20»), un rango de tiempo («2:00–5:30») o un deseo («solo las
   frases útiles»).
3. **Traducción y diccionario.** El asistente traduce solo los clips que elegiste.
4. **Mazo.** Aparece un nuevo catálogo privado en tu cuenta, listo para estudiar en
   <https://study.engramo.app> y en la app móvil.

**Consejo:** para canciones o fragmentos más largos, pide «una tarjeta por cada línea cantada» (o «por frase»): el asistente une los clips vecinos en uno, con el inicio del primero y el final del último. Los subtítulos automáticos cortan las líneas a mitad de frase, así que las tarjetas siguen los límites de los subtítulos: pide una por línea o por frase, no estrofas enteras.

**Nota:** algunos asistentes de IA se niegan a trabajar con letras de canciones. Si el tuyo lo hace, prueba con otro asistente o usa un vídeo con habla (una entrevista, una escena de película, un vlog).

Los tiempos de los clips siempre salen de los subtítulos, así que cada clip reproduce exactamente esa
línea. Más tarde puedes ajustar el inicio y el final de un clip en el editor de tarjetas de la app web.

**Límites:** el vídeo debe permitir la inserción. Un mazo admite hasta 200 clips por paso (el asistente
añade el resto en un segundo paso). Los mazos de YouTube cuentan en tu plan: Free 5 en total, Basic 30
al mes, Pro 100 al mes. Pregunta «¿Cuánto de mi plan de EngrAmo he usado?» para comprobarlo.

## Instrucciones listas para pegar

### 1. Con subtítulos pegados (funciona en todos)

```text
Crea un mazo de EngrAmo a partir de https://www.youtube.com/watch?v=<id>
El vídeo está en inglés; tradúcelo al español. Aquí está la transcripción:
<pega la transcripción o el texto del .srt>
```

### 2. Solo el enlace (puede funcionar con asistentes que ven vídeos)

```text
Crea un mazo de EngrAmo a partir de este vídeo: https://www.youtube.com/watch?v=<id>
Estoy aprendiendo inglés y hablo español. Escribe tú los subtítulos, muéstrame los clips numerados
y déjame elegir los que me quedo.
```

### 3. Solo una parte del vídeo

```text
Crea un mazo de EngrAmo a partir de https://youtu.be/<id>, solo del 2:00 al 5:30.
Inglés → español. Primero muéstrame los clips.
```

### 4. Solo las frases útiles

```text
De este vídeo https://youtu.be/<id>, crea un mazo de EngrAmo «Inglés para conversar» solo con las
frases que puedo usar en una conversación cotidiana. Omite los saludos al público y el relleno.
Propón los clips y espera mi OK antes de traducir.
```

Funciona igual con canciones («solo el estribillo»), escenas de películas o entrevistas.

### 5. La instrucción `create_youtube_deck`

Si tu app tiene un selector de instrucciones (un menú `/` o un botón «prompts»), elige
`create_youtube_deck` y rellena `video` y, si quieres, `from`, `to`, `front_language` y
`back_language`. Si no, escribe:

```text
Usa la instrucción create_youtube_deck: video="https://youtu.be/<id>", front_language="en", back_language="es"
```

### 6. Empieza a estudiar el mazo

```text
Añade todas las tarjetas de mi nuevo mazo de YouTube a mi cola de estudio y activa el shadowing.
```

Con el shadowing repites cada clip en voz alta en la pestaña Shadowing de la app.

[Volver a las guías de configuración](README.md)
