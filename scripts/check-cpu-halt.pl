#!/usr/bin/env perl
# Optional bare-metal codegen test. Host tests cannot execute privileged waits.
use strict;
use warnings;
use File::Temp qw(tempdir);

my $dir = tempdir(CLEANUP => 1);

sub assembly {
    my ($arch, $target) = @_;
    my $file = "$dir/$arch.s";
    system('cargo', 'rustc', '--locked', '--release', '--lib',
        '-p', "aesynx-arch-$arch", '--target', $target, '--',
        '-C', 'link-dead-code', "--emit=asm=$file") == 0
        or die "failed to build $target\n";
    open my $fh, '<', $file or die "$file: $!";
    local $/;
    my $asm = <$fh>;
    $asm =~ s/^[ \t]*(?:#|\/\/).*\n//mg;
    return $asm;
}

sub cpu_method {
    my ($asm, $method) = @_;
    # LLVM may fold identical functions into an alias.
    my ($symbol, $alias) = $asm =~ /^(\w+ArchCpu\d+$method\w*)(?::| = (\w+))$/m
        or die "missing $method\n";
    my $name = $alias // $symbol;
    my ($body) = $asm =~ /^\Q$name\E:\n(.*?)^\.Lfunc_end/ms
        or die "missing body for $method\n";
    return $body;
}

my $x86 = assembly('x86_64', 'x86_64-unknown-none');
my $halt = qr/^(\.L\w+):\s+cli\s+hlt\s+jmp\s+\1$/m;
cpu_method($x86, 'halt_forever') =~ $halt
    or die "x86_64 halt must mask interrupts on every iteration\n";
$x86 =~ /^aesynx_exception_common_halt:\n[^:]*?\n$halt/m
    or die "exception fallback must halt with interrupts masked\n";
cpu_method($x86, 'wait_for_interrupt') =~ /^\s*hlt\s+retq?\s*$/
    or die "x86_64 idle must preserve the interrupt mask and return\n";

my $arm = assembly('aarch64', 'aarch64-unknown-none-softfloat');
cpu_method($arm, 'halt_forever') =~ /^(\.L\w+):\s+msr\s+DAIFSet, #3\s+wfi\s+b\s+\1$/m
    or die "AArch64 halt must mask IRQ and FIQ on every iteration\n";
cpu_method($arm, 'wait_for_interrupt') =~ /^\s*(?:\.cfi_startproc\s+)?wfi\s+ret\s*$/
    or die "AArch64 idle must preserve the interrupt mask and return\n";
print "cpu halt and idle codegen: ok\n";
