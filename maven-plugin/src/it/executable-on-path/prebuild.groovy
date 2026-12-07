import java.nio.file.Files
import java.nio.file.Path

def bin = Files.createDirectories(basedir.toPath().resolve('bin'))

Files.createSymbolicLink(bin.resolve('java-formatter'), Path.of(javaFormatterExecutable))
true
