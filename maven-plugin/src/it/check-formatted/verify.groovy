def read(String relative) {
    new File(basedir, relative).getText('UTF-8')
}

def log = read('build.log')

assert log.contains(':check (default) @ check-formatted')
assert !log.contains('Would reformat')
