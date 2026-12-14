cmake --preset {{PRESET}}
cmake --build --preset {{PRESET}}
ctest --preset {{PRESET}} --output-on-failure --no-tests=error
