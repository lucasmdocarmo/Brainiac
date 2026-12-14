#include <cstdint>
#include <iostream>
#include <limits>
#include <optional>
#include <string_view>

// Borrow input only for this call; return an owned value or explicit failure.
std::optional<std::uint64_t> parse_bounded(std::string_view input, std::uint64_t max) {
    if (input.empty()) {
        return std::nullopt;
    }
    std::uint64_t value = 0;
    for (const char byte : input) {
        if (byte < '0' || byte > '9') {
            return std::nullopt;
        }
        const auto digit = static_cast<std::uint64_t>(byte - '0');
        // Check against the bound before arithmetic; no overflow is required.
        if (digit > max || value > (max - digit) / 10) {
            return std::nullopt;
        }
        value = value * 10 + digit;
    }
    return value;
}

int main() {
    const auto maximum = std::numeric_limits<std::uint64_t>::max();
    // Explicit runtime checks remain active when NDEBUG is defined.
    if (parse_bounded("18446744073709551615", maximum) != maximum ||
        parse_bounded("18446744073709551616", maximum).has_value() ||
        parse_bounded("000000000000000000000001", 1) != 1 ||
        parse_bounded("2", 1).has_value()) {
        std::cerr << "boundary failure\n";
        return 1;
    }
    for (const auto value : {"", "+1", "-1", " 1", "1 ", "1a"}) {
        if (parse_bounded(value, maximum).has_value()) {
            std::cerr << "invalid input accepted\n";
            return 1;
        }
    }
    return 0;
}
