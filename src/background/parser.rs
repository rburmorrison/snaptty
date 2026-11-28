use anyhow::Context as _;

use super::types::{
    BackgroundSpec, GradientAngle, GradientDirection, GradientStop, LinearGradientSpec, RgbaColor,
    StopOffsetPercent,
};

/// Parses a `--background` or `config.toml` background specification string.
///
/// Supports `transparent`, hex colors (`#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`), and CSS
/// `linear-gradient(...)`.
///
/// # Errors
///
/// Returns an error if `input` is empty or does not match a valid background specification.
pub fn parse_background(input: &str) -> anyhow::Result<BackgroundSpec> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Background specification cannot be empty");
    }

    if trimmed.eq_ignore_ascii_case("transparent") {
        return Ok(BackgroundSpec::Transparent);
    }

    if trimmed.starts_with('#') {
        let color = parse_color_token(trimmed)?;
        return Ok(BackgroundSpec::Solid(color));
    }

    if let Some(gradient_body) = strip_ascii_prefix_and_suffix(trimmed, "linear-gradient(", ")") {
        let gradient = parse_linear_gradient_body(gradient_body)
            .with_context(|| format!("Invalid background `{trimmed}`"))?;
        return Ok(BackgroundSpec::LinearGradient(gradient));
    }

    anyhow::bail!(
        "Invalid background `{trimmed}`. Expected `transparent`, a hex color (`#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA`), or `linear-gradient(...)`"
    )
}

/// Parses a single CSS color token (`transparent`, `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA`).
///
/// # Errors
///
/// Returns an error if `input` is not `transparent` or a valid 3-, 4-, 6-, or 8-digit hex color.
pub fn parse_color_token(input: &str) -> anyhow::Result<RgbaColor> {
    let trimmed = input.trim();
    if trimmed.eq_ignore_ascii_case("transparent") {
        return Ok(RgbaColor::TRANSPARENT);
    }

    let Some(digits) = trimmed.strip_prefix('#') else {
        anyhow::bail!(
            "Invalid color `{trimmed}`: expected `transparent` or hex color (`#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA`)"
        );
    };

    match digits.as_bytes() {
        [r, g, b] => {
            let red = parse_nibble(*r, trimmed)? * 17;
            let green = parse_nibble(*g, trimmed)? * 17;
            let blue = parse_nibble(*b, trimmed)? * 17;
            Ok(RgbaColor::new(red, green, blue, u8::MAX))
        }
        [r, g, b, a] => {
            let red = parse_nibble(*r, trimmed)? * 17;
            let green = parse_nibble(*g, trimmed)? * 17;
            let blue = parse_nibble(*b, trimmed)? * 17;
            let alpha = parse_nibble(*a, trimmed)? * 17;
            Ok(RgbaColor::new(red, green, blue, alpha))
        }
        [r1, r2, g1, g2, b1, b2] => {
            let red = parse_byte(*r1, *r2, trimmed)?;
            let green = parse_byte(*g1, *g2, trimmed)?;
            let blue = parse_byte(*b1, *b2, trimmed)?;
            Ok(RgbaColor::new(red, green, blue, u8::MAX))
        }
        [r1, r2, g1, g2, b1, b2, a1, a2] => {
            let red = parse_byte(*r1, *r2, trimmed)?;
            let green = parse_byte(*g1, *g2, trimmed)?;
            let blue = parse_byte(*b1, *b2, trimmed)?;
            let alpha = parse_byte(*a1, *a2, trimmed)?;
            Ok(RgbaColor::new(red, green, blue, alpha))
        }
        _ => anyhow::bail!(
            "Invalid hex color `{trimmed}`: expected `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA`"
        ),
    }
}

fn parse_linear_gradient_body(body: &str) -> anyhow::Result<LinearGradientSpec> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        anyhow::bail!("`linear-gradient(...)` cannot be empty");
    }

    if trimmed.contains(['(', ')']) {
        anyhow::bail!("`linear-gradient(...)` does not support nested parentheses");
    }

    let parts: Vec<&str> = trimmed.split(',').map(str::trim).collect();
    if parts.iter().any(|part| part.is_empty()) {
        anyhow::bail!("`linear-gradient(...)` contains an empty argument");
    }

    let (direction, stop_parts) = parse_optional_direction(&parts)?;
    let mut stops = Vec::with_capacity(stop_parts.len());

    for part in stop_parts {
        stops.push(parse_gradient_stop(part)?);
    }

    LinearGradientSpec::new(direction, stops)
}

fn parse_optional_direction<'a>(
    parts: &'a [&'a str],
) -> anyhow::Result<(GradientDirection, &'a [&'a str])> {
    let Some(first) = parts.first().copied() else {
        anyhow::bail!("`linear-gradient(...)` requires at least 2 color stops");
    };

    if is_to_direction_prefix(first) {
        let direction = parse_direction_keyword(first)?;
        return Ok((direction, &parts[1..]));
    }

    if is_angle_candidate(first) {
        let angle = parse_angle(first)?;
        return Ok((GradientDirection::Angle(angle), &parts[1..]));
    }

    Ok((GradientDirection::ToBottom, parts))
}

fn is_to_direction_prefix(argument: &str) -> bool {
    let Some(head) = argument.get(..2) else {
        return false;
    };

    if !head.eq_ignore_ascii_case("to") {
        return false;
    }

    argument.len() == 2
        || argument
            .as_bytes()
            .get(2)
            .is_some_and(u8::is_ascii_whitespace)
}

fn is_angle_candidate(argument: &str) -> bool {
    argument
        .as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_digit() || matches!(*byte, b'+' | b'-' | b'.'))
}

fn parse_direction_keyword(argument: &str) -> anyhow::Result<GradientDirection> {
    let tokens: Vec<&str> = argument.split_ascii_whitespace().collect();
    let Some((first, side_tokens)) = tokens.split_first() else {
        anyhow::bail!("Invalid gradient direction `{argument}`");
    };

    if !first.eq_ignore_ascii_case("to") {
        anyhow::bail!("Invalid gradient direction `{argument}`");
    }

    match side_tokens {
        [single] => parse_single_side(single, argument),
        [first_side, second_side] => parse_corner_sides(first_side, second_side, argument),
        _ => anyhow::bail!(
            "Invalid gradient direction `{argument}`: expected `to <side>` or `to <vertical> <horizontal>`"
        ),
    }
}

fn parse_single_side(side: &str, original: &str) -> anyhow::Result<GradientDirection> {
    if side.eq_ignore_ascii_case("top") {
        Ok(GradientDirection::ToTop)
    } else if side.eq_ignore_ascii_case("right") {
        Ok(GradientDirection::ToRight)
    } else if side.eq_ignore_ascii_case("bottom") {
        Ok(GradientDirection::ToBottom)
    } else if side.eq_ignore_ascii_case("left") {
        Ok(GradientDirection::ToLeft)
    } else {
        anyhow::bail!("Invalid gradient direction `{original}`: unknown side keyword `{side}`")
    }
}

#[derive(Clone, Copy)]
enum VerticalSide {
    Top,
    Bottom,
}

#[derive(Clone, Copy)]
enum HorizontalSide {
    Left,
    Right,
}

enum AxisSide {
    Vertical(VerticalSide),
    Horizontal(HorizontalSide),
}

fn classify_axis_side(side: &str, original: &str) -> anyhow::Result<AxisSide> {
    if side.eq_ignore_ascii_case("top") {
        Ok(AxisSide::Vertical(VerticalSide::Top))
    } else if side.eq_ignore_ascii_case("bottom") {
        Ok(AxisSide::Vertical(VerticalSide::Bottom))
    } else if side.eq_ignore_ascii_case("left") {
        Ok(AxisSide::Horizontal(HorizontalSide::Left))
    } else if side.eq_ignore_ascii_case("right") {
        Ok(AxisSide::Horizontal(HorizontalSide::Right))
    } else {
        anyhow::bail!("Invalid gradient direction `{original}`: unknown side keyword `{side}`")
    }
}

fn parse_corner_sides(
    first: &str,
    second: &str,
    original: &str,
) -> anyhow::Result<GradientDirection> {
    let first_axis = classify_axis_side(first, original)?;
    let second_axis = classify_axis_side(second, original)?;

    let ((AxisSide::Vertical(vertical), AxisSide::Horizontal(horizontal))
    | (AxisSide::Horizontal(horizontal), AxisSide::Vertical(vertical))) = (first_axis, second_axis)
    else {
        anyhow::bail!(
            "Invalid gradient direction `{original}`: corner requires one vertical (`top`/`bottom`) and one horizontal (`left`/`right`) keyword"
        );
    };

    match (vertical, horizontal) {
        (VerticalSide::Top, HorizontalSide::Right) => Ok(GradientDirection::ToTopRight),
        (VerticalSide::Bottom, HorizontalSide::Right) => Ok(GradientDirection::ToBottomRight),
        (VerticalSide::Bottom, HorizontalSide::Left) => Ok(GradientDirection::ToBottomLeft),
        (VerticalSide::Top, HorizontalSide::Left) => Ok(GradientDirection::ToTopLeft),
    }
}

fn parse_angle(argument: &str) -> anyhow::Result<GradientAngle> {
    if argument.chars().any(char::is_whitespace) {
        anyhow::bail!("Invalid gradient angle `{argument}`: unexpected whitespace");
    }

    let unit_start = argument
        .find(|character: char| character.is_ascii_alphabetic())
        .unwrap_or(argument.len());
    let number_part = &argument[..unit_start];
    let unit_part = &argument[unit_start..];

    if number_part.is_empty() {
        anyhow::bail!("Invalid gradient angle `{argument}`");
    }

    let value: f64 = number_part
        .parse()
        .with_context(|| format!("Invalid gradient angle `{argument}`"))?;
    if !value.is_finite() {
        anyhow::bail!("Invalid gradient angle `{argument}`: value must be finite");
    }

    let degrees = if unit_part.is_empty() {
        if value == 0.0 {
            0.0
        } else {
            anyhow::bail!(
                "Invalid gradient angle `{argument}`: non-zero angle requires a unit (`deg`, `rad`, `grad`, or `turn`)"
            );
        }
    } else if unit_part.eq_ignore_ascii_case("deg") {
        value
    } else if unit_part.eq_ignore_ascii_case("grad") {
        value * 0.9
    } else if unit_part.eq_ignore_ascii_case("rad") {
        value.to_degrees()
    } else if unit_part.eq_ignore_ascii_case("turn") {
        value * 360.0
    } else {
        anyhow::bail!(
            "Invalid gradient angle `{argument}`: unsupported unit `{unit_part}` (expected `deg`, `rad`, `grad`, or `turn`)"
        );
    };

    GradientAngle::from_degrees(degrees)
}

fn parse_gradient_stop(argument: &str) -> anyhow::Result<GradientStop> {
    let tokens: Vec<&str> = argument.split_ascii_whitespace().collect();

    match tokens.as_slice() {
        [color_token] => {
            let color = parse_color_token(color_token)?;
            Ok(GradientStop {
                color,
                position: None,
            })
        }
        [color_token, position_token] => {
            let color = parse_color_token(color_token)?;
            let position = parse_stop_percent(position_token)?;
            Ok(GradientStop {
                color,
                position: Some(position),
            })
        }
        _ => anyhow::bail!(
            "Invalid gradient stop `{argument}`: expected `<color>` or `<color> <percent>%`"
        ),
    }
}

fn parse_stop_percent(token: &str) -> anyhow::Result<StopOffsetPercent> {
    let Some(number_part) = token.strip_suffix('%') else {
        anyhow::bail!("Invalid gradient stop position `{token}`: expected a percentage (`%`)");
    };

    if number_part.is_empty() || number_part.chars().any(char::is_whitespace) {
        anyhow::bail!("Invalid gradient stop position `{token}`: expected `<number>%`");
    }

    let percent: f64 = number_part
        .parse()
        .with_context(|| format!("Invalid gradient stop position `{token}`"))?;

    StopOffsetPercent::new(percent)
}

fn strip_ascii_prefix_and_suffix<'a>(
    value: &'a str,
    prefix: &str,
    suffix: &str,
) -> Option<&'a str> {
    let head = value.get(..prefix.len())?;
    if !head.eq_ignore_ascii_case(prefix) {
        return None;
    }

    let without_prefix = value.get(prefix.len()..)?;
    without_prefix.strip_suffix(suffix)
}

fn parse_nibble(byte: u8, original: &str) -> anyhow::Result<u8> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => anyhow::bail!(
            "Invalid hex color `{original}`: expected `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA`"
        ),
    }
}

fn parse_byte(high: u8, low: u8, original: &str) -> anyhow::Result<u8> {
    let high_nibble = parse_nibble(high, original)?;
    let low_nibble = parse_nibble(low, original)?;
    Ok((high_nibble << 4) | low_nibble)
}
