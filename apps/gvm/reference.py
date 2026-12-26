"""Interpreter over symbolic instructions, without optimization."""
import re
import sys
from pathlib import Path

MIN = -(1 << 63)
MAX = (1 << 63) - 1


def interpret(source):
    labels, program, output = {}, [], bytearray()

    def error(reason):
        output.extend(f"line {line}: {reason}\n".encode())
        return 1, bytes(output)

    for line, raw in enumerate(source.split(b"\n"), 1):
        text = raw.partition(b"#")[0].strip(b" \t\r")
        if not text:
            continue
        if text.endswith(b":"):
            name = text[:-1]
            if not re.fullmatch(rb"[A-Za-z_]\w*", name):
                return error("label")
            if name in labels:
                return error("duplicate")
            labels[name] = len(program)
            continue
        op, *rest = re.split(rb"[ \t]+", text, 1)
        arg = rest[0].strip(b" \t\r") if rest else b""
        if op == b"push":
            if not re.fullmatch(rb"-?[0-9]+", arg):
                return error("integer")
            digits = arg.lstrip(b"-").lstrip(b"0") or b"0"
            if len(digits) > 19:
                return error("integer")
            arg = int(digits) * (-1 if arg.startswith(b"-") else 1)
            if not MIN <= arg <= MAX:
                return error("integer")
        elif op in (b"jmp", b"jz", b"call"):
            if not re.fullmatch(rb"[A-Za-z_]\w*", arg):
                return error("label")
        elif op not in b"pop dup add sub mul div ret print".split():
            return error("opcode")
        elif arg:
            return error("operand")
        program.append((line, op, arg))

    for line, op, arg in program:
        if op in (b"jmp", b"jz", b"call") and arg not in labels:
            return error("undefined")

    stack, returns = [], []
    pc = 0
    for step in range(10001):
        if pc == len(program):
            return 0, bytes(output)
        line, op, arg = program[pc]
        if step == 10000:
            return error("steps")
        pc += 1
        try:
            if op == b"push":
                stack.append(arg)
            elif op == b"dup":
                stack.append(stack[-1])
            elif op == b"pop":
                stack.pop()
            elif op == b"print":
                output.extend(f"{stack.pop()}\n".encode())
            elif op == b"ret":
                pc = returns.pop()
            elif op == b"call":
                returns.append(pc)
                pc = labels[arg]
            elif op == b"jmp" or op == b"jz" and stack.pop() == 0:
                pc = labels[arg]
            elif op != b"jz":
                y = stack.pop()
                x = stack.pop()
                if op == b"div":
                    if not y:
                        return error("zero")
                    z = abs(x) // abs(y)
                    if (x < 0) != (y < 0):
                        z = -z
                else:
                    z = {b"add": x+y, b"sub": x-y, b"mul": x*y}[op]
                if not MIN <= z <= MAX:
                    return error("overflow")
                stack.append(z)
        except IndexError:
            return error("underflow")


if __name__ == "__main__":
    if len(sys.argv) != 2 and not (len(sys.argv) == 3 and sys.argv[2] == "--raw"):
        sys.exit(2)
    try:
        status, data = interpret(Path(sys.argv[1]).read_bytes())
    except OSError:
        sys.exit(2)
    sys.stdout.buffer.write(data)
    sys.exit(status)
