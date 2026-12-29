/* Included by chat.m so the chat snapshot is taken under the same lock as a normal save. */
extern bool mikasa_peer_key(const char *seed, uint8_t *out);
extern size_t mikasa_peer_exchange(const char *key, const char *peer, const uint8_t *data,
                                   size_t count, uint8_t *out, size_t capacity);

static NSArray *peer_pairs(Chat *chat) {
    NSMutableArray *pairs = [NSMutableArray array];
    NSArray *turns = chat[@"turns"];
    for (NSUInteger i = 1; i < turns.count; i++) {
        NSDictionary *q = turns[i-1], *a = turns[i];
        if ([q[@"role"] intValue] != LUNA_ROLE_PERSON || [a[@"role"] intValue] != LUNA_ROLE_LUNA ||
            ![q[@"text"] length] || ![a[@"text"] length]) continue;
        [pairs addObject:@[q[@"text"],a[@"text"],@"Luna"]];
        if (pairs.count > 16) [pairs removeObjectAtIndex:0];
    }
    return pairs;
}

static NSData *peer_snapshot(void) {
    NSMutableArray *rows = [NSMutableArray array];
    @synchronized(guard) {
        for (Chat *chat in chats) {
            NSArray *messages = peer_pairs(chat);
            if (messages.count) [rows addObject:@{@"messages":messages}];
            if (rows.count == 16) break;
        }
    }
    return [NSJSONSerialization dataWithJSONObject:rows options:0 error:nil];
}

static NSInteger peer_merge(NSData *data) {
    NSArray *rows = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
    if (![rows isKindOfClass:NSArray.class] || rows.count > 16) return -1;
    for (NSDictionary *row in rows) {
        if (![row isKindOfClass:NSDictionary.class]) return -1;
        NSArray *pairs = row[@"messages"];
        if (![pairs isKindOfClass:NSArray.class] || !pairs.count || pairs.count > 16) return -1;
        for (NSArray *p in pairs)
            if (![p isKindOfClass:NSArray.class] || p.count < 2 ||
                ![p[0] isKindOfClass:NSString.class] || ![p[1] isKindOfClass:NSString.class]) return -1;
    }
    NSInteger changed = 0;
    @synchronized(guard) {
        for (NSDictionary *row in rows) {
            NSArray *pairs = row[@"messages"];
            Chat *target = nil;
            NSUInteger skip = 0;
            for (Chat *local in chats) {
                NSArray *ours = peer_pairs(local);
                if (!ours.count) continue;
                NSUInteger common = MIN(ours.count, pairs.count);
                NSUInteger i = 0;
                while (i < common && [ours[i][0] isEqual:pairs[i][0]] && [ours[i][1] isEqual:pairs[i][1]]) i++;
                if (i != common) continue;
                if (i == pairs.count) { skip = i; break; }
                if ([[local[@"turns"] lastObject][@"role"] intValue] == LUNA_ROLE_LUNA) {
                    skip = i;
                    target = local;
                }
            }
            if (skip == pairs.count) continue;
            if (!target) {
                target = new_chat();
                NSString *title = pairs[0][0];
                target[@"title"] = [title substringWithRange:[title rangeOfComposedCharacterSequencesForRange:NSMakeRange(0,MIN(70,title.length))]];
            }
            for (NSUInteger n = skip; n < pairs.count; n++) {
                for (NSInteger role = 0; role < 2; role++)
                    [target[@"turns"] addObject:[@{@"role":@(role),@"text":pairs[n][role]} mutableCopy]];
            }
            touched(target);
            changed++;
        }
    }
    return changed;
}

static BOOL syncing;
static void peer_note(NSString *text) {
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"MoonFall" message:text preferredStyle:UIAlertControllerStyleAlert];
    [alert addAction:[UIAlertAction actionWithTitle:@"OK" style:UIAlertActionStyleDefault handler:nil]];
    [luna_top() presentViewController:alert animated:YES completion:nil];
}

void luna_pair(int32_t english) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (syncing || luna_asking()) {
            peer_note(english ? @"Wait for the current request to finish." : @"Aguarde a operação atual terminar.");
            return;
        }
        NSString *key = luna_secret(@"moonfall.peer.key");
        NSString *pin = luna_secret(@"moonfall.peer.pc");
        uint8_t buffer[65];
        if (!key.length) {
            if (!mikasa_peer_key(NULL,buffer)) return;
            key = [NSString stringWithUTF8String:(char *)buffer];
            if (!luna_keep_secret(@"moonfall.peer.key",key)) { peer_note(@"Keychain indisponível."); return; }
        }
        if (!mikasa_peer_key(key.UTF8String, buffer)) { peer_note(@"Erro no Keychain."); return; }
        NSString *device = [NSString stringWithUTF8String:(char *)buffer];
        NSString *intro = pin.length ?
            (english ? @"Start sync on the paired PC. The encrypted connection may use n0 discovery and relays." : @"Inicie a troca no PC pareado. A conexão criptografada pode usar descoberta e retransmissão da n0.") :
            (english ? @"On the same Wi-Fi, paste the PC invitation. Compare this iPhone ID before approving on the PC." : @"No mesmo Wi-Fi, cole o convite do PC. Confira esta identidade do iPhone antes de autorizar no PC.");
        NSString *detail = english ? @"Merge the last 16 chats, up to 16 replies each. No provider keys." : @"Combinar as 16 últimas conversas, até 16 respostas por conversa. Sem as chaves dos provedores.";
        NSString *message = [NSString stringWithFormat:@"%@\n\n%@\n\n%@",intro,device,detail];
        UIAlertController *box = [UIAlertController alertControllerWithTitle:english ? @"Sync chats" : @"Sincronizar conversas" message:message preferredStyle:UIAlertControllerStyleAlert];
        if (!pin.length) [box addTextFieldWithConfigurationHandler:^(UITextField *field) {
            field.placeholder = english ? @"PC invitation" : @"Convite do PC";
            field.autocorrectionType = UITextAutocorrectionTypeNo;
            field.autocapitalizationType = UITextAutocapitalizationTypeNone;
        }];
        __weak UIAlertController *weakBox = box;
        [box addAction:[UIAlertAction actionWithTitle:english ? @"Cancel" : @"Cancelar" style:UIAlertActionStyleCancel handler:nil]];
        if (pin.length) [box addAction:[UIAlertAction actionWithTitle:english ? @"Forget PC" : @"Esquecer PC" style:UIAlertActionStyleDestructive handler:^(UIAlertAction *a) {
            luna_keep_secret(@"moonfall.peer.pc",@"");
            luna_keep_secret(@"moonfall.peer.key",@"");
        }]];
        [box addAction:[UIAlertAction actionWithTitle:english ? @"Sync" : @"Sincronizar" style:UIAlertActionStyleDefault handler:^(UIAlertAction *a) {
            NSString *address = pin.length ? pin : [weakBox.textFields.firstObject.text stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
            NSArray *parts = [address componentsSeparatedByString:@"@"];
            if (!address.length || (!pin.length && parts.count != 2) || [parts.firstObject length] != 64) {
                peer_note(english ? @"Check the PC invitation." : @"Confira o convite do PC."); return;
            }
            syncing = YES;
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
                NSData *source = peer_snapshot();
                NSMutableData *out = [NSMutableData dataWithLength:2*1024*1024];
                size_t size = mikasa_peer_exchange(key.UTF8String,address.UTF8String,source.bytes,source.length,out.mutableBytes,out.length);
                out.length = size;
                NSInteger count = size ? peer_merge(out) : -1;
                BOOL saved = count >= 0 && (pin.length || luna_keep_secret(@"moonfall.peer.pc",parts.firstObject));
                dispatch_async(dispatch_get_main_queue(), ^{
                    syncing = NO;
                    if (!saved) peer_note(english ? @"Could not finish sync. Check the PC and try again." : @"Não consegui concluir a troca. Confira o PC e tente novamente.");
                    else peer_note([NSString stringWithFormat:english ? @"Chats updated on iPhone: %ld" : @"Conversas atualizadas no iPhone: %ld",(long)count]);
                });
            });
        }]];
        [luna_top() presentViewController:box animated:YES completion:nil];
    });
}
