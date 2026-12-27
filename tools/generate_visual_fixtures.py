from pathlib import Path
import math
import wave

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "artifacts" / "visual-fixtures"
FONT = ROOT / "assets" / "fonts" / "Manrope-SemiBold.ttf"


def font(size):
    return ImageFont.truetype(str(FONT), size)


def circle_assets(root, size, alpha, decorated):
    image = Image.new("RGBA", (size, size))
    pixels = image.load()
    centre = (size - 1) / 2
    for y in range(size):
        for x in range(size):
            distance = math.hypot(x - centre, y - centre) / (size * 0.5)
            if distance <= 0.92:
                shade = int(248 - 42 * distance)
                pixels[x, y] = (shade, shade, shade, int(alpha * (1.0 - 0.16 * distance)))
    image.save(root / "hitcircle.png")

    overlay = Image.new("RGBA", (size, size))
    draw = ImageDraw.Draw(overlay)
    width = max(2, round(size * 0.035))
    draw.ellipse((size * 0.035, size * 0.035, size * 0.965, size * 0.965), outline=(255, 255, 255, min(alpha + 90, 255)), width=width)
    draw.ellipse((size * 0.09, size * 0.09, size * 0.91, size * 0.91), outline=(255, 255, 255, int(alpha * 0.32)), width=max(1, width // 2))
    if decorated:
        for angle in (0, 90, 180, 270):
            radians = math.radians(angle)
            x = centre + math.cos(radians) * size * 0.465
            y = centre + math.sin(radians) * size * 0.465
            radius = size * 0.028
            draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=(255, 255, 255, 230))
    overlay.save(root / "hitcircleoverlay.png")

    approach = Image.new("RGBA", (size, size))
    draw = ImageDraw.Draw(approach)
    draw.ellipse((width, width, size - width - 1, size - width - 1), outline=(255, 255, 255, min(alpha + 70, 240)), width=width)
    approach.save(root / "approachcircle.png")


def ring(path, size, width, colour, alpha):
    image = Image.new("RGBA", (size, size))
    draw = ImageDraw.Draw(image)
    draw.ellipse((width, width, size - width - 1, size - width - 1), outline=(*colour, alpha), width=width)
    image.save(path)


def digits(root, hd):
    for prefix, width, height in (("default", 42, 64), ("score", 34, 48), ("combo", 36, 52)):
        for number in range(10):
            image = Image.new("RGBA", (width, height))
            draw = ImageDraw.Draw(image)
            face = font(round(height * 0.84))
            bounds = draw.textbbox((0, 0), str(number), font=face)
            position = ((width - (bounds[2] - bounds[0])) / 2 - bounds[0], (height - (bounds[3] - bounds[1])) / 2 - bounds[1])
            draw.text(position, str(number), font=face, fill=(255, 255, 255, 245))
            image.save(root / f"{prefix}-{number}.png")
            if hd:
                image.resize((width * 2, height * 2), Image.Resampling.LANCZOS).save(root / f"{prefix}-{number}@2x.png")
    image = Image.new("RGBA", (36, 52))
    draw = ImageDraw.Draw(image)
    draw.text((3, -2), "x", font=font(42), fill=(255, 255, 255, 235))
    image.save(root / "score-x.png")


def gameplay_assets(root, ball_size, alpha, hd):
    for frame in range(2):
        image = Image.new("RGBA", (ball_size, ball_size))
        draw = ImageDraw.Draw(image)
        pad = ball_size * 0.06
        draw.ellipse((pad, pad, ball_size - pad, ball_size - pad), fill=(245, 243, 247, alpha), outline=(255, 255, 255, min(255, alpha + 30)), width=max(2, ball_size // 24))
        inner = ball_size * (0.24 + frame * 0.025)
        draw.ellipse((inner, inner, ball_size - inner, ball_size - inner), fill=(74, 68, 82, min(255, alpha + 20)))
        image.save(root / f"sliderb{frame}.png")
        if hd:
            image.resize((ball_size * 2, ball_size * 2), Image.Resampling.LANCZOS).save(root / f"sliderb{frame}@2x.png")
        ring(root / f"sliderfollowcircle-{frame}.png", round(ball_size * 1.35), max(2, ball_size // 24), (255, 255, 255), int(alpha * 0.42))

    arrow = Image.new("RGBA", (ball_size, ball_size))
    draw = ImageDraw.Draw(arrow)
    points = [(ball_size * 0.72, ball_size * 0.50), (ball_size * 0.30, ball_size * 0.24), (ball_size * 0.30, ball_size * 0.76)]
    draw.polygon(points, fill=(255, 255, 255, alpha))
    draw.ellipse((ball_size * 0.08, ball_size * 0.08, ball_size * 0.92, ball_size * 0.92), outline=(255, 255, 255, int(alpha * 0.7)), width=max(2, ball_size // 32))
    arrow.save(root / "reversearrow.png")

    point_size = max(16, ball_size // 4)
    image = Image.new("RGBA", (point_size, point_size))
    ImageDraw.Draw(image).ellipse((2, 2, point_size - 3, point_size - 3), fill=(255, 255, 255, alpha))
    image.save(root / "sliderscorepoint.png")


def cursor_assets(root, size, alpha):
    image = Image.new("RGBA", (size, size))
    glow = Image.new("RGBA", (size, size))
    ImageDraw.Draw(glow).ellipse((size * 0.12, size * 0.12, size * 0.88, size * 0.88), fill=(255, 255, 255, int(alpha * 0.4)))
    image.alpha_composite(glow.filter(ImageFilter.GaussianBlur(size * 0.08)))
    draw = ImageDraw.Draw(image)
    draw.ellipse((size * 0.27, size * 0.27, size * 0.73, size * 0.73), fill=(255, 255, 255, alpha))
    draw.ellipse((size * 0.22, size * 0.22, size * 0.78, size * 0.78), outline=(25, 22, 30, alpha), width=max(1, size // 24))
    image.save(root / "cursor.png")
    trail = image.resize((max(8, size * 2 // 3), max(8, size * 2 // 3)), Image.Resampling.LANCZOS)
    trail.save(root / "cursortrail.png")


def extras(root, accent):
    image = Image.new("RGBA", (96, 96))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((6, 6, 90, 90), radius=18, fill=(*accent, 210))
    draw.text((30, 14), "A", font=font(58), fill=(255, 255, 255, 245))
    image.save(root / "selection-mod-easy.png")
    image.save(root / "pause-continue.png")

    background = Image.new("RGBA", (1280, 720), (25, 23, 34, 255))
    draw = ImageDraw.Draw(background)
    for index in range(9):
        x = index * 180 - 80
        draw.polygon([(x, 720), (x + 410, 0), (x + 550, 0), (x + 140, 720)], fill=(32 + index % 2 * 4, 29, 43, 255))
    background.save(root / "menu-background.png")


def make_skin(name, title, author, colours, size, alpha, hd, decorated, accent):
    root = OUT / name
    root.mkdir(parents=True, exist_ok=True)
    circle_assets(root, size, alpha, decorated)
    gameplay_assets(root, size // 2, alpha, hd)
    cursor_assets(root, max(32, size // 3), alpha)
    digits(root, hd)
    extras(root, accent)
    ini = ["[General]", f"Name: {title}", f"Author: {author}", "Version: 2.7", "", "[Colours]"]
    ini += [f"Combo{index}: {','.join(map(str, colour))}" for index, colour in enumerate(colours, 1)]
    ini += ["", "[Gameplay]", "HitCirclePrefix: default", "HitCircleOverlap: 2", ""]
    (root / "skin.ini").write_text("\n".join(ini), encoding="utf-8")
    with wave.open(str(root / "normal-hitnormal.wav"), "wb") as output:
        output.setnchannels(1)
        output.setsampwidth(2)
        output.setframerate(44100)
        samples = bytearray()
        for index in range(4410):
            fade = 1.0 - index / 4410
            value = int(math.sin(index * 0.12) * fade * 7000)
            samples += value.to_bytes(2, "little", signed=True)
        output.writeframes(samples)


make_skin("large", "Prism Large", "OSB visual test", [(255, 102, 171), (102, 204, 255), (154, 123, 255)], 192, 245, False, True, (255, 102, 171))
make_skin("soft", "Whisper Soft", "OSB visual test", [(240, 176, 104), (112, 200, 174), (126, 163, 216)], 64, 122, True, False, (112, 200, 174))
print(OUT)
